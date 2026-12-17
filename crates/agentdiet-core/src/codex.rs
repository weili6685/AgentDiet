use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use memchr::memmem;
use rayon::prelude::*;
use rusqlite::{Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

use crate::guard::{
    BackupEntry, GuardError, RestoreManifest, atomic_replace_in_place, atomic_replace_with_backup,
    check_disk_space_for_backup, find_running_process, sha256_bytes, write_manifest_atomic,
};
use crate::protocol::{
    ActionKind, CompactMode, CompactOptions, CompactReport, FileCompactOutcome, Finding,
    SafetyTier, format_bytes,
};
use crate::scanner::{dir_physical_bytes, mtime_days_ago};
use crate::transcode::{
    ImageTranscoder, ImageTransformAction, PLACEHOLDER_1X1_PNG_RAW, detect_raw_b64_image,
    is_data_image_uri,
};

/// Audit Codex directories and caches under `home`. Strictly read-only.
pub fn audit_codex(home: &Path) -> Vec<Finding> {
    let mut findings = Vec::new();
    let codex_dir = home.join(".codex");

    if codex_dir.exists() {
        // 1. Session-Sacred Protected items (never deleted; eligible for lossless compaction)
        let sessions_dir = codex_dir.join("sessions");
        if sessions_dir.exists() {
            let bytes = dir_physical_bytes(&sessions_dir);
            if bytes > 0 {
                let (jsonl_cnt, zst_cnt) = count_rollout_extensions(&sessions_dir);
                findings.push(Finding {
                    id: "codex:sessions".into(),
                    provider: "codex".into(),
                    label: "Codex Sessions (Session-Sacred)".into(),
                    path: sessions_dir,
                    physical_bytes: bytes,
                    tier: SafetyTier::Protected,
                    action: ActionKind::CompactSessionMedia,
                    reason: "Local conversation history — NEVER deleted. Use `agentdiet compact codex` to losslessly shrink embedded screenshots & generated images (typically 70-93%).".into(),
                    evidence: vec![
                        format!("{jsonl_cnt} .jsonl files, {zst_cnt} .zst files"),
                        "Protected by Session-Sacred hard guard".into(),
                    ],
                });
            }
        }

        let archived_dir = codex_dir.join("archived_sessions");
        if archived_dir.exists() {
            let bytes = dir_physical_bytes(&archived_dir);
            if bytes > 0 {
                let (jsonl_cnt, zst_cnt) = count_rollout_extensions(&archived_dir);
                findings.push(Finding {
                    id: "codex:archived_sessions".into(),
                    provider: "codex".into(),
                    label: "Codex Archived Sessions (Session-Sacred)".into(),
                    path: archived_dir,
                    physical_bytes: bytes,
                    tier: SafetyTier::Protected,
                    action: ActionKind::CompactSessionMedia,
                    reason: "Archived conversations — NEVER deleted; supports lossless media compaction.".into(),
                    evidence: vec![format!("{jsonl_cnt} .jsonl files, {zst_cnt} .zst files")],
                });
            }
        }

        let hist_db = codex_dir.join("thread_history_1.sqlite");
        if hist_db.exists() {
            let bytes = dir_physical_bytes(&hist_db);
            if bytes > 0 {
                let mut evidence = vec!["SQLite thread history mirror".into()];
                if let Some((pages, free, img_gen_rows)) = inspect_codex_sqlite(&hist_db) {
                    evidence.push(format!("pages={pages}, freelist={free}"));
                    if img_gen_rows > 0 {
                        evidence.push(format!("{img_gen_rows} imageGeneration rows (often 50%+ of DB)"));
                    }
                }
                findings.push(Finding {
                    id: "codex:thread_history_sqlite".into(),
                    provider: "codex".into(),
                    label: "Codex Thread History DB (Session-Sacred)".into(),
                    path: hist_db,
                    physical_bytes: bytes,
                    tier: SafetyTier::Protected,
                    action: ActionKind::CompactSessionMedia,
                    reason: "Mirrors chat items & generated image blobs — NEVER deleted; compactable in-place with VACUUM when Codex is closed.".into(),
                    evidence,
                });
            }
        }

        // 2. Review items (generated_images, computer-use, worktrees)
        for (sub, label, reason) in [
            (
                "generated_images",
                "Codex Generated Images",
                "Standalone PNG outputs already saved on disk; review before removing.",
            ),
            (
                "computer-use",
                "Codex Computer-Use Artifacts",
                "Desktop automation screenshots/artifacts; review before removing.",
            ),
            (
                "worktrees",
                "Codex Worktrees Directory",
                "Git/workspace checkouts created by Codex; inspect dirty state & recency before removing.",
            ),
        ] {
            let p = codex_dir.join(sub);
            if p.exists() {
                let bytes = dir_physical_bytes(&p);
                if bytes >= 10 * 1024 * 1024 {
                    let age = mtime_days_ago(&p)
                        .map(|d| format!("last modified {d}d ago"))
                        .unwrap_or_default();
                    findings.push(Finding {
                        id: format!("codex:{sub}"),
                        provider: "codex".into(),
                        label: label.into(),
                        path: p,
                        physical_bytes: bytes,
                        tier: SafetyTier::Review,
                        action: ActionKind::TrashPath,
                        reason: reason.into(),
                        evidence: if age.is_empty() { vec![] } else { vec![age] },
                    });
                }
            }
        }

        // 2b. Existing AgentDiet backup directories (transparency for "why didn't free space jump yet?")
        let ag_backups = codex_dir.join(".agentdiet-backups");
        if ag_backups.exists() {
            let bytes = dir_physical_bytes(&ag_backups);
            if bytes >= 5 * 1024 * 1024 {
                findings.push(Finding {
                    id: "codex:agentdiet_backups".into(),
                    provider: "codex".into(),
                    label: "AgentDiet Codex Backups (Purge in Time Machine)".into(),
                    path: ag_backups,
                    physical_bytes: bytes,
                    tier: SafetyTier::Review,
                    action: ActionKind::NeverDelete,
                    reason: "Safety backups from previous AgentDiet runs. Open Codex to verify chats, then purge in Time Machine or `agentdiet purge-backup` to reclaim disk space.".into(),
                    evidence: vec!["Purgeable in Time Machine tab once verified".into()],
                });
            }
        }

        // 3. Safe pure temporary/cache paths inside ~/.codex
        for sub in [".tmp", "cache"] {
            let p = codex_dir.join(sub);
            if p.exists() {
                let bytes = dir_physical_bytes(&p);
                if bytes >= 5 * 1024 * 1024 {
                    findings.push(Finding {
                        id: format!("codex:{sub}"),
                        provider: "codex".into(),
                        label: format!("Codex Temp/Cache ({sub})"),
                        path: p,
                        physical_bytes: bytes,
                        tier: SafetyTier::Safe,
                        action: ActionKind::TrashPath,
                        reason: "Rebuildable temporary staging / HTTP cache.".into(),
                        evidence: vec!["Safe to move to Trash when idle".into()],
                    });
                }
            }
        }
    }

    // 4. macOS Library Caches & Sparkle updater downloads
    let sparkle = home.join("Library/Caches/com.openai.codex/org.sparkle-project.Sparkle");
    if sparkle.exists() {
        let bytes = dir_physical_bytes(&sparkle);
        if bytes >= 5 * 1024 * 1024 {
            findings.push(Finding {
                id: "codex:sparkle_updates".into(),
                provider: "codex".into(),
                label: "Codex Sparkle Update Downloads".into(),
                path: sparkle,
                physical_bytes: bytes,
                tier: SafetyTier::Safe,
                action: ActionKind::TrashPath,
                reason: "Downloaded app auto-updater archives; does not affect sessions.".into(),
                evidence: vec!["Sparkle updater cache".into()],
            });
        }
    }

    let app_cache = home.join("Library/Caches/Codex/Default");
    if app_cache.exists() {
        let bytes = dir_physical_bytes(&app_cache);
        if bytes >= 20 * 1024 * 1024 {
            let age = mtime_days_ago(&app_cache).unwrap_or(0);
            findings.push(Finding {
                id: "codex:app_cache".into(),
                provider: "codex".into(),
                label: "Codex App HTTP/WebView Cache".into(),
                path: app_cache,
                physical_bytes: bytes,
                tier: if age >= 7 { SafetyTier::Safe } else { SafetyTier::Review },
                action: ActionKind::TrashPath,
                reason: "Desktop WebView cache; quit Codex before cleaning if recently active.".into(),
                evidence: vec![format!("last modified {age}d ago")],
            });
        }
    }

    // 5. Previous Codex runtimes (`codex-primary-runtime.previous-*`)
    let runtimes = home.join(".cache/codex-runtimes");
    if runtimes.exists() {
        if let Ok(rd) = fs::read_dir(&runtimes) {
            for entry in rd.flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                if name.starts_with("codex-primary-runtime.previous-") {
                    let p = entry.path();
                    let bytes = dir_physical_bytes(&p);
                    if bytes >= 1024 * 1024 {
                        findings.push(Finding {
                            id: format!("codex:old_runtime:{name}"),
                            provider: "codex".into(),
                            label: format!("Codex Previous Runtime ({name})"),
                            path: p,
                            physical_bytes: bytes,
                            tier: SafetyTier::Safe,
                            action: ActionKind::TrashPath,
                            reason: "Leftover runtime from a previous Codex upgrade (active runtime is untouched).".into(),
                            evidence: vec!["Matched *.previous-* prefix".into()],
                        });
                    }
                }
            }
        }
    }

    findings
}

fn count_rollout_extensions(dir: &Path) -> (usize, usize) {
    let mut jsonl = 0;
    let mut zst = 0;
    for entry in WalkDir::new(dir).follow_links(false).into_iter().flatten() {
        if entry.file_type().is_file() {
            match entry.path().extension().and_then(|e| e.to_str()) {
                Some("jsonl") => jsonl += 1,
                Some("zst") => zst += 1,
                _ => {}
            }
        }
    }
    (jsonl, zst)
}

fn inspect_codex_sqlite(db_path: &Path) -> Option<(u64, u64, u64)> {
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let conn = Connection::open_with_flags(db_path, flags).ok()?;
    let pages: u64 = conn
        .query_row("PRAGMA page_count", [], |r| r.get(0))
        .ok()?;
    let free: u64 = conn
        .query_row("PRAGMA freelist_count", [], |r| r.get(0))
        .ok()?;
    let img_gen: u64 = conn
        .query_row(
            "SELECT count(*) FROM thread_items WHERE item_type = 'imageGeneration'",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0);
    Some((pages, free, img_gen))
}

/// Extract the segment UUID (last UUID in filename) used by `history_base.thread_id`.
pub fn extract_segment_id(path: &Path) -> Option<String> {
    let name = path.file_name()?.to_str()?;
    // Strip `.jsonl.zst` or `.jsonl`
    let stem = name
        .strip_suffix(".jsonl.zst")
        .or_else(|| name.strip_suffix(".jsonl"))
        .unwrap_or(name);
    // Filenames look like `rollout-2026-09-01T17-01-44-<tid>` or `...-<tid>_<seg_id>`
    if let Some((_, seg)) = stem.rsplit_once('_') {
        if looks_like_uuid(seg) {
            return Some(seg.to_string());
        }
    }
    // Single segment: last 36 chars if UUID
    if stem.len() >= 36 {
        let tail = &stem[stem.len() - 36..];
        if looks_like_uuid(tail) {
            return Some(tail.to_string());
        }
    }
    None
}

fn looks_like_uuid(s: &str) -> bool {
    s.len() == 36
        && s.as_bytes()[8] == b'-'
        && s.as_bytes()[13] == b'-'
        && s.as_bytes()[18] == b'-'
        && s.as_bytes()[23] == b'-'
        && s.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-')
}

/// Read just the first line of a `.jsonl` or `.jsonl.zst` to extract parent `history_base.thread_id`.
fn peek_parent_segment(path: &Path) -> Option<String> {
    let first_line = read_first_line(path).ok()?;
    let rec: Value = serde_json::from_str(&first_line).ok()?;
    if rec.get("type")?.as_str()? != "session_meta" {
        return None;
    }
    rec.get("payload")?
        .get("history_base")?
        .get("thread_id")?
        .as_str()
        .map(|s| s.to_string())
}

fn read_first_line(path: &Path) -> Result<String> {
    let is_zst = path.extension().and_then(|e| e.to_str()) == Some("zst");
    let mut buf = Vec::with_capacity(64 * 1024);
    let mut chunk = [0u8; 8192];
    if is_zst {
        let fh = fs::File::open(path)?;
        let mut dec = zstd::stream::read::Decoder::new(fh)?;
        loop {
            let n = dec.read(&mut chunk)?;
            if n == 0 {
                break;
            }
            if let Some(pos) = chunk[..n].iter().position(|&b| b == b'\n') {
                buf.extend_from_slice(&chunk[..pos]);
                break;
            }
            buf.extend_from_slice(&chunk[..n]);
            if buf.len() > 4 * 1024 * 1024 {
                break;
            }
        }
    } else {
        let mut fh = fs::File::open(path)?;
        loop {
            let n = fh.read(&mut chunk)?;
            if n == 0 {
                break;
            }
            if let Some(pos) = chunk[..n].iter().position(|&b| b == b'\n') {
                buf.extend_from_slice(&chunk[..pos]);
                break;
            }
            buf.extend_from_slice(&chunk[..n]);
            if buf.len() > 4 * 1024 * 1024 {
                break;
            }
        }
    }
    Ok(String::from_utf8_lossy(&buf).into_owned())
}

/// Topologically sort rollout files so every parent segment is compacted BEFORE its child segments.
fn topological_sort_rollouts(
    files: Vec<PathBuf>,
    parent_map: &HashMap<PathBuf, Option<String>>,
) -> Vec<PathBuf> {
    let mut seg_to_idx: HashMap<String, usize> = HashMap::new();
    let mut parent_of: Vec<Option<String>> = Vec::with_capacity(files.len());
    for (idx, p) in files.iter().enumerate() {
        if let Some(seg) = extract_segment_id(p) {
            seg_to_idx.insert(seg, idx);
        }
        parent_of.push(parent_map.get(p).cloned().flatten());
    }

    let mut visited = vec![false; files.len()];
    let mut visiting = vec![false; files.len()];
    let mut order = Vec::with_capacity(files.len());

    fn dfs(
        u: usize,
        parent_of: &[Option<String>],
        seg_to_idx: &HashMap<String, usize>,
        visited: &mut [bool],
        visiting: &mut [bool],
        order: &mut Vec<usize>,
    ) {
        if visited[u] || visiting[u] {
            return;
        }
        visiting[u] = true;
        if let Some(parent_seg) = &parent_of[u] {
            if let Some(&p_idx) = seg_to_idx.get(parent_seg) {
                dfs(p_idx, parent_of, seg_to_idx, visited, visiting, order);
            }
        }
        visiting[u] = false;
        visited[u] = true;
        order.push(u);
    }

    for i in 0..files.len() {
        dfs(
            i,
            &parent_of,
            &seg_to_idx,
            &mut visited,
            &mut visiting,
            &mut order,
        );
    }

    order.into_iter().map(|i| files[i].clone()).collect()
}

/// Origin category of embedded media inside a Codex JSONL record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecordMediaClass {
    /// Image explicitly attached/pasted by the user (`user input_image` / `user_message` / `userMessage`).
    UserPasted,
    /// Historical context-compaction duplicate snapshot (`type == "compacted"`).
    CompactedCheckpoint,
    /// Machine-generated / tool-captured media (simulator/browser screenshots, `imageGeneration`, UI mirrors).
    AgentMedia,
}

/// Classify a Codex JSONL record into UserPasted, CompactedCheckpoint, or AgentMedia.
pub fn classify_record_media(rec: &Value) -> RecordMediaClass {
    let rtype = rec.get("type").and_then(|v| v.as_str()).unwrap_or("");
    if rtype == "compacted" {
        return RecordMediaClass::CompactedCheckpoint;
    }
    if let Some(payload) = rec.get("payload").and_then(|v| v.as_object()) {
        let ptype = payload.get("type").and_then(|v| v.as_str()).unwrap_or("");
        let role = payload.get("role").and_then(|v| v.as_str()).unwrap_or("");
        if rtype == "response_item" && ptype == "message" && role == "user" {
            return RecordMediaClass::UserPasted;
        }
        if rtype == "event_msg" && ptype == "user_message" {
            return RecordMediaClass::UserPasted;
        }
        if rtype == "event_msg" && ptype == "item_completed" {
            if let Some(item_type) = payload
                .get("item")
                .and_then(|i| i.get("type"))
                .and_then(|t| t.as_str())
            {
                if item_type == "userMessage" || item_type == "user_message" {
                    return RecordMediaClass::UserPasted;
                }
            }
        }
    }
    RecordMediaClass::AgentMedia
}

/// Resolve the per-image action for a given record class and compaction options.
pub fn action_for_record(class: RecordMediaClass, opts: &CompactOptions) -> ImageTransformAction {
    match class {
        RecordMediaClass::UserPasted => {
            if opts.preserve_user_images {
                ImageTransformAction::KeepOriginal
            } else {
                match opts.mode {
                    CompactMode::StripAgent => ImageTransformAction::StripToPlaceholder,
                    CompactMode::Smart | CompactMode::Archive => ImageTransformAction::Thumbnail,
                }
            }
        }
        RecordMediaClass::CompactedCheckpoint => ImageTransformAction::StripToPlaceholder,
        RecordMediaClass::AgentMedia => match opts.mode {
            CompactMode::Smart | CompactMode::Archive => ImageTransformAction::Thumbnail,
            CompactMode::StripAgent => ImageTransformAction::StripToPlaceholder,
        },
    }
}

/// Content-addressed cold archive manifest enabling 100% original-pixel restoration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArchiveManifest {
    pub schema_version: u32,
    pub created_at: DateTime<Utc>,
    pub provider: String,
    pub archive_dir: PathBuf,
    pub unique_blobs: usize,
    pub total_blob_bytes: u64,
    pub files: Vec<ArchiveFileEntry>,
    pub sqlite_backup: Option<BackupEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArchiveFileEntry {
    pub path: PathBuf,
    pub original_canonical_sha256: String,
    pub replacements: Vec<ArchiveReplacement>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArchiveReplacement {
    pub line_index: usize,
    /// RFC 6901 JSON Pointer to the replaced image string inside the parsed JSON record.
    pub json_pointer: String,
    pub original_sha256: String,
}

fn is_b64_like(s: &str) -> bool {
    s.bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'+' || b == b'/' || b == b'=')
}

fn is_canonical_raw_image(s: &str) -> bool {
    if s == PLACEHOLDER_1X1_PNG_RAW || detect_raw_b64_image(s).is_some() {
        return true;
    }
    if s.len() >= 64 && s.starts_with("iVBORw0KGgo") && is_b64_like(s) {
        return true;
    }
    if s.len() >= 128 && s.starts_with("/9j/") && is_b64_like(s) {
        return true;
    }
    false
}

/// Canonicalize a JSON value while replacing all image payloads with constant tokens,
/// so we can mathematically prove ZERO conversation text/keys/diffs were altered.
fn canonical_non_image_json(v: &Value) -> Value {
    match v {
        Value::String(s) => {
            if is_data_image_uri(s) {
                Value::String("<DATA_IMG>".into())
            } else if is_canonical_raw_image(s) {
                Value::String("<RAW_IMG>".into())
            } else {
                Value::String(s.clone())
            }
        }
        Value::Array(arr) => Value::Array(arr.iter().map(canonical_non_image_json).collect()),
        Value::Object(map) => {
            let mut out = serde_json::Map::new();
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            for k in keys {
                // Ignore remapped end_byte_offset when comparing text equivalence
                if k == "end_byte_offset" {
                    out.insert(k.clone(), Value::String("<OFFSET>".into()));
                } else {
                    out.insert(k.clone(), canonical_non_image_json(&map[k]));
                }
            }
            Value::Object(out)
        }
        other => other.clone(),
    }
}

/// Canonicalize a JSON value preserving ALL pixels/strings verbatim (only normalizing key order
/// and `end_byte_offset`), used to prove 100% bit-exact pixel restoration in `unarchive_codex`.
fn canonical_full_json(v: &Value) -> Value {
    match v {
        Value::Array(arr) => Value::Array(arr.iter().map(canonical_full_json).collect()),
        Value::Object(map) => {
            let mut out = serde_json::Map::new();
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            for k in keys {
                if k == "end_byte_offset" {
                    out.insert(k.clone(), Value::String("<OFFSET>".into()));
                } else {
                    out.insert(k.clone(), canonical_full_json(&map[k]));
                }
            }
            Value::Object(out)
        }
        other => other.clone(),
    }
}

fn escape_json_pointer_token(token: &str) -> String {
    token.replace('~', "~0").replace('/', "~1")
}

struct TransformStats {
    data_uri_changed: usize,
    raw_b64_changed: usize,
    user_preserved: usize,
    compacted_stripped: usize,
    agent_compacted: usize,
}

impl TransformStats {
    fn new() -> Self {
        Self {
            data_uri_changed: 0,
            raw_b64_changed: 0,
            user_preserved: 0,
            compacted_stripped: 0,
            agent_compacted: 0,
        }
    }

    fn total_changed(&self) -> usize {
        self.data_uri_changed + self.raw_b64_changed
    }
}

struct ArchiveSink<'a> {
    archive_dir: &'a Path,
    dry_run: bool,
    blob_sizes: &'a mut HashMap<String, u64>,
    line_index: usize,
    file_replacements: &'a mut Vec<ArchiveReplacement>,
}

impl<'a> ArchiveSink<'a> {
    fn record_original(&mut self, pointer: String, original_str: &str) -> Result<()> {
        let hash = sha256_bytes(original_str.as_bytes());
        if !self.blob_sizes.contains_key(&hash) {
            let compressed = zstd::bulk::compress(original_str.as_bytes(), 3)?;
            let sz = compressed.len() as u64;
            if !self.dry_run {
                let blob_path = archive_blob_path(self.archive_dir, &hash);
                if !blob_path.exists() {
                    if let Some(parent) = blob_path.parent() {
                        fs::create_dir_all(parent)?;
                    }
                    fs::write(&blob_path, &compressed)?;
                }
            }
            self.blob_sizes.insert(hash.clone(), sz);
        }
        self.file_replacements.push(ArchiveReplacement {
            line_index: self.line_index,
            json_pointer: pointer,
            original_sha256: hash,
        });
        Ok(())
    }
}

fn archive_blob_path(archive_dir: &Path, sha256: &str) -> PathBuf {
    let prefix = &sha256[..2.min(sha256.len())];
    archive_dir
        .join("blobs")
        .join(prefix)
        .join(format!("{sha256}.zst"))
}

fn transform_json_value(
    v: &mut Value,
    pointer: &str,
    class: RecordMediaClass,
    action: ImageTransformAction,
    tx: &mut ImageTranscoder,
    stats: &mut TransformStats,
    mut archive: Option<&mut ArchiveSink<'_>>,
) -> Result<()> {
    match v {
        Value::String(s) => {
            if is_data_image_uri(s) {
                if action == ImageTransformAction::KeepOriginal {
                    if class == RecordMediaClass::UserPasted {
                        stats.user_preserved += 1;
                    }
                    return Ok(());
                }
                let (new_val, changed) = tx.transform_data_uri(s, action);
                if changed {
                    if let Some(ref mut sink) = archive {
                        sink.record_original(pointer.to_string(), s)?;
                    }
                    *s = new_val;
                    stats.data_uri_changed += 1;
                    match class {
                        RecordMediaClass::CompactedCheckpoint => stats.compacted_stripped += 1,
                        RecordMediaClass::AgentMedia | RecordMediaClass::UserPasted => {
                            stats.agent_compacted += 1
                        }
                    }
                }
            } else if let Some(fmt) = detect_raw_b64_image(s) {
                if action == ImageTransformAction::KeepOriginal {
                    if class == RecordMediaClass::UserPasted {
                        stats.user_preserved += 1;
                    }
                    return Ok(());
                }
                let (new_val, changed) = tx.transform_raw_b64(s, fmt, action);
                if changed {
                    if let Some(ref mut sink) = archive {
                        sink.record_original(pointer.to_string(), s)?;
                    }
                    *s = new_val;
                    stats.raw_b64_changed += 1;
                    match class {
                        RecordMediaClass::CompactedCheckpoint => stats.compacted_stripped += 1,
                        RecordMediaClass::AgentMedia | RecordMediaClass::UserPasted => {
                            stats.agent_compacted += 1
                        }
                    }
                }
            }
        }
        Value::Array(arr) => {
            for (idx, item) in arr.iter_mut().enumerate() {
                let child_ptr = format!("{pointer}/{idx}");
                transform_json_value(
                    item,
                    &child_ptr,
                    class,
                    action,
                    tx,
                    stats,
                    archive.as_deref_mut(),
                )?;
            }
        }
        Value::Object(map) => {
            for (k, val) in map.iter_mut() {
                let child_ptr = format!("{pointer}/{}", escape_json_pointer_token(k));
                transform_json_value(
                    val,
                    &child_ptr,
                    class,
                    action,
                    tx,
                    stats,
                    archive.as_deref_mut(),
                )?;
            }
        }
        _ => {}
    }
    Ok(())
}

/// Compute which files belong to a recently modified thread lineage (any segment newer than
/// `older_than_days` protects the ENTIRE paginated lineage so active threads are never touched).
fn collect_recent_lineage_files(
    ordered_files: &[PathBuf],
    parent_map: &HashMap<PathBuf, Option<String>>,
    older_than_days: u64,
) -> HashSet<PathBuf> {
    let mut seg_to_idx: HashMap<String, usize> = HashMap::new();
    let mut parent_idx: Vec<Option<usize>> = vec![None; ordered_files.len()];
    for (idx, p) in ordered_files.iter().enumerate() {
        if let Some(sid) = extract_segment_id(p) {
            seg_to_idx.insert(sid, idx);
        }
    }
    for (idx, p) in ordered_files.iter().enumerate() {
        if let Some(parent_seg) = parent_map.get(p).and_then(|o| o.as_deref()) {
            if let Some(&pidx) = seg_to_idx.get(parent_seg) {
                parent_idx[idx] = Some(pidx);
            }
        }
    }

    // Find root ancestor index for every file
    let mut root_of = Vec::with_capacity(ordered_files.len());
    for i in 0..ordered_files.len() {
        let mut cur = i;
        let mut hops = 0;
        while let Some(p) = parent_idx[cur] {
            cur = p;
            hops += 1;
            if hops > ordered_files.len() {
                break;
            }
        }
        root_of.push(cur);
    }

    // Compute minimum age (newest segment) per lineage root
    let mut min_age_by_root: HashMap<usize, u64> = HashMap::new();
    for (idx, p) in ordered_files.iter().enumerate() {
        let age = mtime_days_ago(p).unwrap_or(0);
        let root = root_of[idx];
        min_age_by_root
            .entry(root)
            .and_modify(|m| *m = (*m).min(age))
            .or_insert(age);
    }

    let mut recent = HashSet::new();
    for (idx, p) in ordered_files.iter().enumerate() {
        let lineage_min_age = min_age_by_root.get(&root_of[idx]).copied().unwrap_or(0);
        if lineage_min_age < older_than_days {
            recent.insert(p.clone());
        }
    }
    recent
}

/// Losslessly compact Codex rollout files (`.jsonl` and `.jsonl.zst`) with:
/// - Three-tier media strategy (`Smart` / `StripAgent` / `Archive`)
/// - User-pasted image preservation (default on) & lineage-safe `older_than_days` filter
/// - Exact LF byte splitting (immune to Unicode `\u2028`/`\u2029`)
/// - Parent->child topological ordering & exact `history_base.end_byte_offset` remapping
/// - Per-line non-image SHA-256 verification
/// - Atomic backup (`RestoreManifest`) or deduplicated cold blob archive (`ArchiveManifest`)
/// - Optional `thread_history_1.sqlite` compaction + projection & turn offset sync + VACUUM
pub fn compact_codex(codex_home: &Path, opts: &CompactOptions) -> Result<CompactReport> {
    compact_codex_with_progress(codex_home, opts, None)
}

pub fn compact_codex_with_progress(
    codex_home: &Path,
    opts: &CompactOptions,
    on_progress: Option<&dyn Fn(usize, usize, &Path, u64)>,
) -> Result<CompactReport> {
    if !opts.dry_run && !opts.allow_while_running {
        if let Some(proc_info) =
            find_running_process("Codex.app").or_else(|| find_running_process("codex"))
        {
            return Err(GuardError::AppRunning(format!("Codex ({proc_info})")).into());
        }
    }

    let mut candidate_files = Vec::new();
    for sub in ["sessions", "archived_sessions"] {
        let dir = codex_home.join(sub);
        if !dir.exists() {
            continue;
        }
        for entry in WalkDir::new(&dir).follow_links(false).into_iter().flatten() {
            if !entry.file_type().is_file() {
                continue;
            }
            let p = entry.path();
            let is_rollout = matches!(
                p.extension().and_then(|e| e.to_str()),
                Some("jsonl") | Some("zst")
            );
            if is_rollout {
                candidate_files.push(p.to_path_buf());
            }
        }
    }

    // Pre-read L0 `history_base.thread_id` ONCE in parallel across all files (avoids 4x redundant opens).
    let parent_map: HashMap<PathBuf, Option<String>> = candidate_files
        .par_iter()
        .map(|p| (p.clone(), peek_parent_segment(p)))
        .collect();

    // Must sort topologically BEFORE filtering by min_file_bytes so parent offset maps exist for children!
    let ordered_files = topological_sort_rollouts(candidate_files, &parent_map);

    // Lineage-safe recency filter: skip entire thread if any segment is newer than `older_than_days`.
    let recent_files: HashSet<PathBuf> = match opts.older_than_days {
        Some(days) if days > 0 => collect_recent_lineage_files(&ordered_files, &parent_map, days),
        _ => HashSet::new(),
    };

    let ts = Utc::now().format("%Y%m%dT%H%M%SZ").to_string();
    let backup_dir = opts
        .backup_dir
        .clone()
        .unwrap_or_else(|| codex_home.join(".agentdiet-backups").join(&ts));
    let archive_dir = opts
        .archive_dir
        .clone()
        .unwrap_or_else(|| codex_home.join(".agentdiet-archive").join(&ts));

    // Disk-space preflight before mutating any file (prevents mid-run ENOSPC!).
    if !opts.dry_run && opts.mode != CompactMode::Archive {
        let mut est_backup_bytes: u64 = ordered_files
            .iter()
            .filter(|p| !recent_files.contains(*p))
            .filter_map(|p| fs::metadata(p).ok().map(|m| m.len()))
            .filter(|&sz| sz >= opts.min_file_bytes)
            .sum();
        if opts.include_sqlite {
            let db = codex_home.join("thread_history_1.sqlite");
            if let Ok(m) = fs::metadata(&db) {
                est_backup_bytes = est_backup_bytes.saturating_add(m.len());
            }
        }
        check_disk_space_for_backup(&backup_dir, est_backup_bytes)?;
    }
    let total_candidates = ordered_files.len();
    let manifest_created_at = Utc::now();
    let mut processed_idx: usize = 0;

    // Share transcoder across files so duplicate screenshots across subagent forks decode ONCE.
    let mut shared_tx = ImageTranscoder::new(opts.max_dim, opts.jpeg_quality);

    // SIMD byte-substring finders for zero-copy passthrough of non-image JSONL lines.
    let find_data_uri = memmem::Finder::new(b"data:image/");
    let find_raw_png = memmem::Finder::new(b"iVBORw0KGgo");
    let find_raw_jpg = memmem::Finder::new(b"/9j/");
    let has_img_needle = |buf: &[u8]| -> bool {
        find_data_uri.find(buf).is_some()
            || find_raw_png.find(buf).is_some()
            || find_raw_jpg.find(buf).is_some()
    };

    // Track byte offset maps for compacted segments (needed for paginated children AND SQLite thread_turns sync)
    let mut parent_offset_maps: HashMap<String, HashMap<u64, u64>> = HashMap::new();
    let mut final_eof_by_segment: HashMap<String, (u64, u64)> = HashMap::new();
    let mut outcomes = Vec::new();
    let mut backup_entries: Vec<BackupEntry> = Vec::new();

    // Archive-mode state (deduplicated SHA-256 blob store across all files)
    let mut archive_blob_sizes: HashMap<String, u64> = HashMap::new();
    let mut archive_file_entries: Vec<ArchiveFileEntry> = Vec::new();

    // Identify segments that are referenced as `history_base.thread_id` by any child
    let mut referenced_parents: HashSet<String> = HashSet::new();
    for parent_opt in parent_map.values() {
        if let Some(parent_seg) = parent_opt {
            referenced_parents.insert(parent_seg.clone());
        }
    }

    let mut total_orig: u64 = 0;
    let mut total_comp: u64 = 0;
    let mut files_modified: usize = 0;
    let mut files_skipped_recent: usize = 0;
    let mut total_user_preserved: usize = 0;
    let mut total_compacted_stripped: usize = 0;
    let mut total_agent_compacted: usize = 0;

    for path in &ordered_files {
        processed_idx += 1;
        if let Some(cb) = on_progress {
            cb(
                processed_idx,
                total_candidates,
                path,
                total_orig.saturating_sub(total_comp),
            );
        }
        if recent_files.contains(path) {
            files_skipped_recent += 1;
            continue;
        }

        let orig_disk_size = fs::metadata(path).map(|m| m.len()).unwrap_or(0);
        let seg_id = extract_segment_id(path);
        let has_compacted_parent = parent_map
            .get(path)
            .and_then(|o| o.as_deref())
            .map(|ps| parent_offset_maps.contains_key(ps))
            .unwrap_or(false);

        if orig_disk_size < opts.min_file_bytes && !has_compacted_parent {
            continue;
        }

        let is_zst = path.extension().and_then(|e| e.to_str()) == Some("zst");
        let raw_bytes = if is_zst {
            let fh = fs::File::open(path)?;
            let mut dec = zstd::stream::read::Decoder::new(fh)?;
            let mut buf = Vec::new();
            dec.read_to_end(&mut buf)?;
            buf
        } else {
            fs::read(path)?
        };

        // Whole-file SIMD fast path: zero JSON parsing if file contains no image payloads and needs no lineage remap.
        if !has_compacted_parent && !has_img_needle(&raw_bytes) {
            total_orig += orig_disk_size;
            total_comp += orig_disk_size;
            outcomes.push(FileCompactOutcome {
                path: path.clone(),
                original_bytes: orig_disk_size,
                compacted_bytes: orig_disk_size,
                images_total: 0,
                images_unique: 0,
                raw_b64_images: 0,
                user_images_preserved: 0,
                compacted_images_stripped: 0,
                agent_images_compacted: 0,
                lineage_remapped: None,
                text_hash_verified: true,
                modified: false,
            });
            continue;
        }

        let unique_before = shared_tx.unique_count();
        let mut stats = TransformStats::new();
        let mut lineage_remapped: Option<String> = None;

        let mut orig_hasher = Sha256::new();
        let mut new_hasher = Sha256::new();
        let mut orig_full_hasher = Sha256::new();

        let mut file_replacements: Vec<ArchiveReplacement> = Vec::new();

        let mut offset_map: HashMap<u64, u64> = HashMap::new();
        offset_map.insert(0, 0);
        let mut old_pos: u64 = 0;
        let mut new_pos: u64 = 0;
        let mut out_raw = Vec::with_capacity(raw_bytes.len().min(8 * 1024 * 1024));

        let raw_lines: Vec<&[u8]> = raw_bytes.split(|&b| b == b'\n').collect();
        let last_idx = raw_lines.len().saturating_sub(1);

        for (idx, line_b) in raw_lines.iter().enumerate() {
            let has_nl = idx < last_idx;
            let old_len = (line_b.len() + usize::from(has_nl)) as u64;

            if line_b.is_empty() {
                if has_nl {
                    out_raw.push(b'\n');
                }
                old_pos += old_len;
                new_pos += u64::from(has_nl);
                offset_map.insert(old_pos, new_pos);
                continue;
            }

            // Per-line SIMD zero-copy fast path: skip serde_json completely on pure-text lines (idx > 0).
            if idx > 0 && !has_img_needle(line_b) {
                if opts.mode == CompactMode::Archive {
                    orig_full_hasher.update(b"RAW:");
                    orig_full_hasher.update(line_b);
                }
                out_raw.extend_from_slice(line_b);
                if has_nl {
                    out_raw.push(b'\n');
                }
                old_pos += old_len;
                new_pos += old_len;
                offset_map.insert(old_pos, new_pos);
                continue;
            }

            let out_line: Vec<u8> = match serde_json::from_slice::<Value>(line_b) {
                Ok(mut rec) => {
                    let orig_full_bytes = if opts.mode == CompactMode::Archive {
                        Some(serde_json::to_vec(&canonical_full_json(&rec)).unwrap_or_default())
                    } else {
                        None
                    };
                    let orig_canon =
                        serde_json::to_vec(&canonical_non_image_json(&rec)).unwrap_or_default();

                    let mut line_remapped = false;
                    // Remap `history_base.end_byte_offset` if parent segment was compacted
                    if idx == 0 && rec.get("type").and_then(|v| v.as_str()) == Some("session_meta")
                    {
                        if let Some(hb) = rec
                            .get_mut("payload")
                            .and_then(|p| p.get_mut("history_base"))
                            .and_then(|h| h.as_object_mut())
                        {
                            if let (Some(parent_seg), Some(old_cut)) = (
                                hb.get("thread_id").and_then(|v| v.as_str()).map(String::from),
                                hb.get("end_byte_offset").and_then(|v| v.as_u64()),
                            ) {
                                if let Some(pmap) = parent_offset_maps.get(&parent_seg) {
                                    if let Some(&new_cut) = pmap.get(&old_cut) {
                                        hb.insert("end_byte_offset".into(), Value::from(new_cut));
                                        lineage_remapped = Some(format!("{old_cut}->{new_cut}"));
                                        line_remapped = true;
                                    }
                                }
                            }
                        }
                    }

                    let changed_before = stats.total_changed();
                    let class = classify_record_media(&rec);
                    let action = action_for_record(class, opts);

                    if opts.mode == CompactMode::Archive {
                        let mut sink = ArchiveSink {
                            archive_dir: &archive_dir,
                            dry_run: opts.dry_run,
                            blob_sizes: &mut archive_blob_sizes,
                            line_index: idx,
                            file_replacements: &mut file_replacements,
                        };
                        transform_json_value(
                            &mut rec,
                            "",
                            class,
                            action,
                            &mut shared_tx,
                            &mut stats,
                            Some(&mut sink),
                        )?;
                    } else {
                        transform_json_value(
                            &mut rec,
                            "",
                            class,
                            action,
                            &mut shared_tx,
                            &mut stats,
                            None,
                        )?;
                    }

                    let line_img_changed = stats.total_changed() > changed_before;
                    if line_img_changed || line_remapped {
                        orig_hasher.update(&orig_canon);
                        let new_canon =
                            serde_json::to_vec(&canonical_non_image_json(&rec)).unwrap_or_default();
                        new_hasher.update(&new_canon);
                        if let Some(ref full_b) = orig_full_bytes {
                            orig_full_hasher.update(b"JSON:");
                            orig_full_hasher.update(full_b);
                        }
                        serde_json::to_vec(&rec).unwrap_or_else(|_| line_b.to_vec())
                    } else {
                        // Emit untouched lines (including preserved user-image lines) verbatim!
                        if opts.mode == CompactMode::Archive {
                            if idx == 0 {
                                if let Some(ref full_b) = orig_full_bytes {
                                    orig_full_hasher.update(b"JSON:");
                                    orig_full_hasher.update(full_b);
                                }
                            } else {
                                orig_full_hasher.update(b"RAW:");
                                orig_full_hasher.update(line_b);
                            }
                        }
                        line_b.to_vec()
                    }
                }
                Err(_) => {
                    if opts.mode == CompactMode::Archive {
                        orig_full_hasher.update(b"RAW:");
                        orig_full_hasher.update(line_b);
                    }
                    // Passthrough any partial/truncated crash line untouched
                    line_b.to_vec()
                }
            };

            out_raw.extend_from_slice(&out_line);
            if has_nl {
                out_raw.push(b'\n');
            }
            old_pos += old_len;
            new_pos += (out_line.len() + usize::from(has_nl)) as u64;
            offset_map.insert(old_pos, new_pos);
        }

        let text_verified = orig_hasher.finalize() == new_hasher.finalize();
        if !text_verified {
            return Err(GuardError::TextIntegrityMismatch(path.display().to_string()).into());
        }

        let has_changes = stats.total_changed() > 0 || lineage_remapped.is_some();
        let (final_disk_bytes, compacted_disk_size) = if has_changes {
            let bytes = if is_zst {
                let mut enc = zstd::stream::write::Encoder::new(Vec::new(), 3)?;
                enc.write_all(&out_raw)?;
                enc.finish()?
            } else {
                out_raw
            };
            let len = bytes.len() as u64;
            (Some(bytes), len)
        } else {
            (None, orig_disk_size)
        };

        let should_write = has_changes
            && (compacted_disk_size < orig_disk_size || lineage_remapped.is_some());

        total_orig += orig_disk_size;
        total_comp += if should_write {
            compacted_disk_size
        } else {
            orig_disk_size
        };
        total_user_preserved += stats.user_preserved;
        total_compacted_stripped += stats.compacted_stripped;
        total_agent_compacted += stats.agent_compacted;

        if should_write {
            if let Some(ref sid) = seg_id {
                if referenced_parents.contains(sid) || opts.include_sqlite {
                    parent_offset_maps.insert(sid.clone(), offset_map);
                }
                final_eof_by_segment.insert(sid.clone(), (old_pos, new_pos));
            }
            if opts.mode == CompactMode::Archive {
                archive_file_entries.push(ArchiveFileEntry {
                    path: path.clone(),
                    original_canonical_sha256: hex::encode(orig_full_hasher.finalize()),
                    replacements: file_replacements,
                });
                if !opts.dry_run {
                    if let Some(ref bytes) = final_disk_bytes {
                        atomic_replace_in_place(path, bytes)?;
                        // Incremental atomic flush of archive_manifest.json so mid-run abort stays recoverable!
                        let mpath = archive_dir.join("archive_manifest.json");
                        let partial = ArchiveManifest {
                            schema_version: 1,
                            created_at: manifest_created_at,
                            provider: "codex".into(),
                            archive_dir: archive_dir.clone(),
                            unique_blobs: archive_blob_sizes.len(),
                            total_blob_bytes: archive_blob_sizes.values().sum(),
                            files: archive_file_entries.clone(),
                            sqlite_backup: None,
                        };
                        fs::create_dir_all(&archive_dir)?;
                        atomic_replace_in_place(&mpath, &serde_json::to_vec_pretty(&partial)?)?;
                    }
                }
            } else if !opts.dry_run {
                if let Some(ref bytes) = final_disk_bytes {
                    let entry = atomic_replace_with_backup(path, bytes, &backup_dir)?;
                    backup_entries.push(entry);
                    // Incremental atomic flush of restore_manifest.json after every modified file!
                    let mpath = backup_dir.join("restore_manifest.json");
                    let partial = RestoreManifest {
                        created_at: manifest_created_at,
                        provider: "codex".into(),
                        entries: backup_entries.clone(),
                    };
                    write_manifest_atomic(&mpath, &partial)?;
                }
            }
            files_modified += 1;
        }

        outcomes.push(FileCompactOutcome {
            path: path.clone(),
            original_bytes: orig_disk_size,
            compacted_bytes: if should_write {
                compacted_disk_size
            } else {
                orig_disk_size
            },
            images_total: stats.total_changed(),
            images_unique: shared_tx.unique_count().saturating_sub(unique_before),
            raw_b64_images: stats.raw_b64_changed,
            user_images_preserved: stats.user_preserved,
            compacted_images_stripped: stats.compacted_stripped,
            agent_images_compacted: stats.agent_compacted,
            lineage_remapped,
            text_hash_verified: text_verified,
            modified: should_write,
        });
    }

    // Optional SQLite `thread_history_1.sqlite` compaction + projection & turn offset sync
    let mut sqlite_before = None;
    let mut sqlite_after = None;
    let mut sqlite_rows_compacted = 0usize;
    let mut sqlite_projection_updated = 0usize;
    let mut archive_sqlite_backup: Option<BackupEntry> = None;

    let hist_db = codex_home.join("thread_history_1.sqlite");
    if opts.include_sqlite && hist_db.exists() {
        let before_sz = fs::metadata(&hist_db).map(|m| m.len()).unwrap_or(0);
        sqlite_before = Some(before_sz);
        let sqlite_bdir = if opts.mode == CompactMode::Archive {
            archive_dir.join("sqlite_backup")
        } else {
            backup_dir.clone()
        };
        let (rows_c, proj_u, after_sz, maybe_backup) = compact_codex_sqlite(
            &hist_db,
            opts,
            &final_eof_by_segment,
            &parent_offset_maps,
            &sqlite_bdir,
        )?;
        sqlite_rows_compacted = rows_c;
        sqlite_projection_updated = proj_u;
        sqlite_after = Some(after_sz);
        if let Some(be) = maybe_backup {
            if opts.mode == CompactMode::Archive {
                archive_sqlite_backup = Some(be);
            } else {
                backup_entries.push(be);
            }
        }
    }

    let backup_manifest = if !opts.dry_run && !backup_entries.is_empty() {
        let manifest_path = backup_dir.join("restore_manifest.json");
        let manifest = RestoreManifest {
            created_at: manifest_created_at,
            provider: "codex".into(),
            entries: backup_entries,
        };
        write_manifest_atomic(&manifest_path, &manifest)?;
        Some(manifest_path)
    } else {
        None
    };

    let archive_unique_blobs = archive_blob_sizes.len();
    let archive_blob_bytes: u64 = archive_blob_sizes.values().sum();
    let archive_manifest =
        if opts.mode == CompactMode::Archive && !opts.dry_run && !archive_file_entries.is_empty() {
            fs::create_dir_all(&archive_dir)?;
            let manifest_path = archive_dir.join("archive_manifest.json");
            let manifest = ArchiveManifest {
                schema_version: 1,
                created_at: manifest_created_at,
                provider: "codex".into(),
                archive_dir: archive_dir.clone(),
                unique_blobs: archive_unique_blobs,
                total_blob_bytes: archive_blob_bytes,
                files: archive_file_entries,
                sqlite_backup: archive_sqlite_backup,
            };
            atomic_replace_in_place(&manifest_path, &serde_json::to_vec_pretty(&manifest)?)?;
            Some(manifest_path)
        } else {
            None
        };

    // Include SQLite before/after in aggregate totals so `bytes_saved == original_bytes - compacted_bytes`
    // and reduction percentage is strictly bounded in 0%..=100% (fixes >100% bug!).
    let combined_orig = total_orig.saturating_add(sqlite_before.unwrap_or(0));
    let combined_comp = total_comp.saturating_add(sqlite_after.unwrap_or(0));

    Ok(CompactReport {
        provider: "codex".into(),
        mode: opts.mode,
        dry_run: opts.dry_run,
        preserve_user_images: opts.preserve_user_images,
        older_than_days: opts.older_than_days,
        files_scanned: outcomes.len(),
        files_skipped_recent,
        files_modified,
        original_bytes: combined_orig,
        compacted_bytes: combined_comp,
        bytes_saved: combined_orig.saturating_sub(combined_comp),
        user_images_preserved: total_user_preserved,
        compacted_images_stripped: total_compacted_stripped,
        agent_images_compacted: total_agent_compacted,
        sqlite_before_bytes: sqlite_before,
        sqlite_after_bytes: sqlite_after,
        sqlite_rows_compacted,
        sqlite_projection_updated,
        backup_manifest,
        archive_manifest,
        archive_unique_blobs,
        archive_blob_bytes,
        outcomes,
    })
}

/// Restore 100% original pixels and paginated lineage offsets from an `archive_manifest.json`
/// produced by `--mode archive`, verifying full-content canonical SHA-256 on every file.
pub fn unarchive_codex(manifest_path: &Path) -> Result<usize> {
    let raw = fs::read_to_string(manifest_path)
        .with_context(|| format!("read archive manifest {}", manifest_path.display()))?;
    let manifest: ArchiveManifest = serde_json::from_str(&raw)?;
    let archive_root = if manifest.archive_dir.exists() {
        manifest.archive_dir.clone()
    } else {
        manifest_path
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .to_path_buf()
    };

    let mut blob_cache: HashMap<String, String> = HashMap::new();
    let mut parent_offset_maps: HashMap<String, HashMap<u64, u64>> = HashMap::new();
    let mut restored_files = 0usize;

    // `manifest.files` is stored in parent->child topological order.
    for entry in &manifest.files {
        let is_zst = entry.path.extension().and_then(|e| e.to_str()) == Some("zst");
        let raw_bytes = if is_zst {
            let fh = fs::File::open(&entry.path)?;
            let mut dec = zstd::stream::read::Decoder::new(fh)?;
            let mut buf = Vec::new();
            dec.read_to_end(&mut buf)?;
            buf
        } else {
            fs::read(&entry.path)?
        };

        let mut by_line: HashMap<usize, Vec<&ArchiveReplacement>> = HashMap::new();
        for rep in &entry.replacements {
            by_line.entry(rep.line_index).or_default().push(rep);
        }

        let mut offset_map: HashMap<u64, u64> = HashMap::new();
        offset_map.insert(0, 0);
        let mut old_pos: u64 = 0;
        let mut new_pos: u64 = 0;
        let mut out_raw = Vec::with_capacity(raw_bytes.len());
        let mut restored_full_hasher = Sha256::new();

        let raw_lines: Vec<&[u8]> = raw_bytes.split(|&b| b == b'\n').collect();
        let last_idx = raw_lines.len().saturating_sub(1);

        for (idx, line_b) in raw_lines.iter().enumerate() {
            let has_nl = idx < last_idx;
            let old_len = (line_b.len() + usize::from(has_nl)) as u64;
            if line_b.is_empty() {
                if has_nl {
                    out_raw.push(b'\n');
                }
                old_pos += old_len;
                new_pos += u64::from(has_nl);
                offset_map.insert(old_pos, new_pos);
                continue;
            }

            if idx > 0 && !by_line.contains_key(&idx) {
                restored_full_hasher.update(b"RAW:");
                restored_full_hasher.update(line_b);
                out_raw.extend_from_slice(line_b);
                if has_nl {
                    out_raw.push(b'\n');
                }
                old_pos += old_len;
                new_pos += old_len;
                offset_map.insert(old_pos, new_pos);
                continue;
            }

            let out_line = match serde_json::from_slice::<Value>(line_b) {
                Ok(mut rec) => {
                    let mut line_modified = false;
                    // Remap paginated lineage back to restored parent offset
                    if idx == 0 && rec.get("type").and_then(|v| v.as_str()) == Some("session_meta")
                    {
                        if let Some(hb) = rec
                            .get_mut("payload")
                            .and_then(|p| p.get_mut("history_base"))
                            .and_then(|h| h.as_object_mut())
                        {
                            if let (Some(parent_seg), Some(comp_cut)) = (
                                hb.get("thread_id").and_then(|v| v.as_str()).map(String::from),
                                hb.get("end_byte_offset").and_then(|v| v.as_u64()),
                            ) {
                                if let Some(pmap) = parent_offset_maps.get(&parent_seg) {
                                    if let Some(&restored_cut) = pmap.get(&comp_cut) {
                                        hb.insert(
                                            "end_byte_offset".into(),
                                            Value::from(restored_cut),
                                        );
                                        line_modified = true;
                                    }
                                }
                            }
                        }
                    }

                    if let Some(reps) = by_line.get(&idx) {
                        for rep in reps {
                            let orig_str = if let Some(cached) = blob_cache.get(&rep.original_sha256)
                            {
                                cached.clone()
                            } else {
                                let bpath = archive_blob_path(&archive_root, &rep.original_sha256);
                                let compressed = fs::read(&bpath).with_context(|| {
                                    format!("missing archive blob {}", bpath.display())
                                })?;
                                let raw_blob = zstd::stream::decode_all(&compressed[..])?;
                                let s = String::from_utf8(raw_blob)?;
                                let actual_sha = sha256_bytes(s.as_bytes());
                                if actual_sha != rep.original_sha256 {
                                    return Err(GuardError::TextIntegrityMismatch(format!(
                                        "archive blob checksum mismatch for {}",
                                        bpath.display()
                                    ))
                                    .into());
                                }
                                blob_cache.insert(rep.original_sha256.clone(), s.clone());
                                s
                            };

                            let slot = rec.pointer_mut(&rep.json_pointer).ok_or_else(|| {
                                anyhow::anyhow!(
                                    "JSON pointer {} not found at line {} of {}",
                                    rep.json_pointer,
                                    idx,
                                    entry.path.display()
                                )
                            })?;
                            *slot = Value::String(orig_str);
                            line_modified = true;
                        }
                    }

                    let full_canon =
                        serde_json::to_vec(&canonical_full_json(&rec)).unwrap_or_default();
                    restored_full_hasher.update(b"JSON:");
                    restored_full_hasher.update(&full_canon);

                    if line_modified {
                        serde_json::to_vec(&rec).unwrap_or_else(|_| line_b.to_vec())
                    } else {
                        line_b.to_vec()
                    }
                }
                Err(_) => {
                    restored_full_hasher.update(b"RAW:");
                    restored_full_hasher.update(line_b);
                    line_b.to_vec()
                }
            };

            out_raw.extend_from_slice(&out_line);
            if has_nl {
                out_raw.push(b'\n');
            }
            old_pos += old_len;
            new_pos += (out_line.len() + usize::from(has_nl)) as u64;
            offset_map.insert(old_pos, new_pos);
        }

        let actual_full_hash = hex::encode(restored_full_hasher.finalize());
        if actual_full_hash != entry.original_canonical_sha256 {
            return Err(GuardError::TextIntegrityMismatch(format!(
                "unarchive pixel/text canonical hash mismatch on {}",
                entry.path.display()
            ))
            .into());
        }

        let disk_bytes = if is_zst {
            let mut enc = zstd::stream::write::Encoder::new(Vec::new(), 3)?;
            enc.write_all(&out_raw)?;
            enc.finish()?
        } else {
            out_raw
        };
        atomic_replace_in_place(&entry.path, &disk_bytes)?;

        if let Some(sid) = extract_segment_id(&entry.path) {
            parent_offset_maps.insert(sid, offset_map);
        }
        restored_files += 1;
    }

    // Restore SQLite backup if present
    if let Some(ref sq) = manifest.sqlite_backup {
        let backup_bytes = fs::read(&sq.backup_path)?;
        if sha256_bytes(&backup_bytes) != sq.original_sha256 {
            return Err(GuardError::TextIntegrityMismatch(format!(
                "SQLite backup checksum mismatch for {}",
                sq.backup_path.display()
            ))
            .into());
        }
        atomic_replace_in_place(&sq.original_path, &backup_bytes)?;
        restored_files += 1;
    }

    Ok(restored_files)
}

fn compact_codex_sqlite(
    db_path: &Path,
    opts: &CompactOptions,
    eof_map: &HashMap<String, (u64, u64)>,
    segment_offset_maps: &HashMap<String, HashMap<u64, u64>>,
    backup_dir: &Path,
) -> Result<(usize, usize, u64, Option<BackupEntry>)> {
    let before_sz = fs::metadata(db_path)?.len();
    let where_clause = if opts.preserve_user_images {
        "(item_type = 'imageGeneration' OR (item_type != 'userMessage' AND instr(item_json, 'data:image/') > 0))"
    } else {
        "(item_type = 'imageGeneration' OR instr(item_json, 'data:image/') > 0)"
    };

    if opts.dry_run {
        let conn = Connection::open_with_flags(
            db_path,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        let sql = format!("SELECT count(*) FROM thread_items WHERE {where_clause}");
        let img_rows: usize = conn.query_row(&sql, [], |r| r.get(0)).unwrap_or(0);
        return Ok((img_rows, eof_map.len(), before_sz, None));
    }

    // Flush WAL into main DB first so the backup copy is self-contained, then verify integrity.
    {
        let pre_conn = Connection::open(db_path).context("open thread_history_1.sqlite")?;
        let _ = pre_conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);");
        let integrity: String = pre_conn.query_row("PRAGMA integrity_check", [], |r| r.get(0))?;
        if integrity != "ok" {
            anyhow::bail!("SQLite integrity_check failed before compaction: {integrity}");
        }
    }

    // Back up original SQLite file before touching it
    let orig_bytes = fs::read(db_path)?;
    let orig_hash = sha256_bytes(&orig_bytes);
    fs::create_dir_all(backup_dir)?;
    let backup_path = backup_dir.join(format!("{}_thread_history_1.sqlite", &orig_hash[..12]));
    fs::write(&backup_path, &orig_bytes)?;

    let mut conn = Connection::open(db_path).context("reopen thread_history_1.sqlite")?;

    // Introspect projection_state columns across Codex CLI/Desktop schema versions
    let has_items_rev_offset: bool = {
        let mut stmt = conn.prepare("PRAGMA table_info(thread_history_projection_state)")?;
        let cols: Vec<String> = stmt
            .query_map([], |r| r.get::<_, String>(1))?
            .filter_map(|r| r.ok())
            .collect();
        cols.iter().any(|c| c == "items_revision_byte_offset")
    };

    let mut tx_img = ImageTranscoder::new(opts.max_dim, opts.jpeg_quality);
    let sqlite_action = match opts.mode {
        CompactMode::StripAgent => ImageTransformAction::StripToPlaceholder,
        CompactMode::Smart | CompactMode::Archive => ImageTransformAction::Thumbnail,
    };
    let mut rows_compacted = 0usize;
    let mut proj_updated = 0usize;

    {
        let db_tx = conn.transaction()?;
        let select_sql = format!(
            "SELECT thread_id, turn_id, item_id, item_json FROM thread_items WHERE {where_clause}"
        );
        let candidates: Vec<(String, String, String, String)> = {
            let mut stmt = db_tx.prepare(&select_sql)?;
            let mapped = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?;
            mapped.filter_map(|r| r.ok()).collect()
        };

        let mut upd_stmt = db_tx.prepare(
            "UPDATE thread_items SET item_json = ?1 WHERE thread_id = ?2 AND turn_id = ?3 AND item_id = ?4",
        )?;
        for (tid, turn_id, item_id, item_json) in candidates {
            if let Ok(mut val) = serde_json::from_str::<Value>(&item_json) {
                let mut row_stats = TransformStats::new();
                transform_json_value(
                    &mut val,
                    "",
                    RecordMediaClass::AgentMedia,
                    sqlite_action,
                    &mut tx_img,
                    &mut row_stats,
                    None,
                )?;
                if row_stats.total_changed() > 0 {
                    if let Ok(new_json) = serde_json::to_string(&val) {
                        if new_json.len() < item_json.len() {
                            upd_stmt.execute(rusqlite::params![new_json, tid, turn_id, item_id])?;
                            rows_compacted += 1;
                        }
                    }
                }
            }
        }
        drop(upd_stmt);

        // Sync thread_history_projection_state byte offsets for compacted segments
        if !eof_map.is_empty() {
            let sql = if has_items_rev_offset {
                "UPDATE thread_history_projection_state \
                 SET next_rollout_byte_offset = ?1, items_revision_byte_offset = ?1 \
                 WHERE thread_id = ?2 AND next_rollout_byte_offset = ?3"
            } else {
                "UPDATE thread_history_projection_state \
                 SET next_rollout_byte_offset = ?1 \
                 WHERE thread_id = ?2 AND next_rollout_byte_offset = ?3"
            };
            let mut ps_stmt = db_tx.prepare(sql)?;
            for (seg_id, (old_eof, new_eof)) in eof_map {
                let changed = ps_stmt.execute(rusqlite::params![
                    *new_eof as i64,
                    seg_id,
                    *old_eof as i64
                ])?;
                proj_updated += changed;
            }
        }

        // Remap thread_turns.rollout_byte_offset / rollout_end_byte_offset if present
        if !segment_offset_maps.is_empty() {
            let turn_cols: Vec<String> = {
                let mut stmt = db_tx.prepare("PRAGMA table_info(thread_turns)")?;
                stmt.query_map([], |r| r.get::<_, String>(1))?
                    .filter_map(|r| r.ok())
                    .collect()
            };
            if turn_cols.iter().any(|c| c == "rollout_byte_offset")
                && turn_cols.iter().any(|c| c == "rollout_end_byte_offset")
            {
                let mut sel_turns = db_tx.prepare(
                    "SELECT turn_id, rollout_byte_offset, rollout_end_byte_offset \
                     FROM thread_turns WHERE thread_id = ?1",
                )?;
                let mut upd_turn = db_tx.prepare(
                    "UPDATE thread_turns \
                     SET rollout_byte_offset = ?1, rollout_end_byte_offset = ?2 \
                     WHERE thread_id = ?3 AND turn_id = ?4",
                )?;
                for (seg_id, omap) in segment_offset_maps {
                    let rows: Vec<(String, Option<i64>, Option<i64>)> = sel_turns
                        .query_map([seg_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
                        .filter_map(|r| r.ok())
                        .collect();
                    for (turn_id, start_off, end_off) in rows {
                        let new_start = start_off.map(|o| {
                            omap.get(&(o as u64)).copied().map(|n| n as i64).unwrap_or(o)
                        });
                        let new_end = end_off.map(|o| {
                            omap.get(&(o as u64)).copied().map(|n| n as i64).unwrap_or(o)
                        });
                        if new_start != start_off || new_end != end_off {
                            upd_turn.execute(rusqlite::params![
                                new_start,
                                new_end,
                                seg_id,
                                turn_id
                            ])?;
                        }
                    }
                }
            }
        }
        db_tx.commit()?;
    }

    if rows_compacted > 0 {
        conn.execute_batch("VACUUM;")?;
    }
    let post_check: String = conn.query_row("PRAGMA integrity_check", [], |r| r.get(0))?;
    if post_check != "ok" {
        anyhow::bail!("SQLite integrity_check failed after compaction: {post_check}");
    }
    drop(conn);

    let after_sz = fs::metadata(db_path)?.len();
    let backup_entry = BackupEntry {
        original_path: db_path.to_path_buf(),
        backup_path,
        original_sha256: orig_hash,
        original_bytes: before_sz,
        compacted_bytes: after_sz,
    };

    let _ = format_bytes(after_sz);
    Ok((rows_compacted, proj_updated, after_sz, Some(backup_entry)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::guard::restore_from_manifest;
    use crate::protocol::CompactMode;
    use crate::transcode::PLACEHOLDER_1X1_PNG_URI;
    use base64::Engine;
    use base64::engine::general_purpose::STANDARD as B64;
    use image::{DynamicImage, Rgba, RgbaImage};
    use std::io::Cursor;

    fn sample_png_b64(seed: u32) -> String {
        let mut img = RgbaImage::new(900, 900);
        for y in 0..900u32 {
            for x in 0..900u32 {
                img.put_pixel(
                    x,
                    y,
                    Rgba([
                        ((x.wrapping_mul(31 + seed) ^ y.wrapping_mul(17)) & 0xff) as u8,
                        ((x + y + seed) & 0xff) as u8,
                        ((x ^ y) & 0xff) as u8,
                        255,
                    ]),
                );
            }
        }
        let mut buf = Cursor::new(Vec::new());
        DynamicImage::ImageRgba8(img)
            .write_to(&mut buf, image::ImageFormat::Png)
            .unwrap();
        B64.encode(buf.into_inner())
    }

    fn build_two_segment_fixture(dir: &Path) -> (PathBuf, PathBuf, String, String, String, u64) {
        let sess_dir = dir.join("sessions/2026/12/16");
        fs::create_dir_all(&sess_dir).unwrap();

        let user_png_b64 = sample_png_b64(1);
        let agent_png_b64 = sample_png_b64(2);
        let user_uri = format!("data:image/png;base64,{user_png_b64}");
        let agent_uri = format!("data:image/png;base64,{agent_png_b64}");

        let tid = "01a05c18-27bb-7751-be39-07bbd58ab36c";
        let seg2 = "01a05c33-f7c4-75b0-80bd-3d8f2066e4ce";

        let l0 = serde_json::json!({
            "type": "session_meta",
            "payload": { "id": tid, "history_mode": "paginated" }
        })
        .to_string();
        // L1: User-pasted screenshot (MUST stay 100% original pixels when preserve_user_images=true)
        let l1 = serde_json::json!({
            "type": "response_item",
            "payload": {
                "type": "message",
                "role": "user",
                "content": [
                    { "type": "input_text", "text": "keep\u{2028}this\u{2029}user prompt" },
                    { "type": "input_image", "image_url": user_uri }
                ]
            }
        })
        .to_string();
        // L2: Agent tool output screenshot
        let l2 = serde_json::json!({
            "type": "response_item",
            "payload": {
                "type": "custom_tool_call_output",
                "output": [
                    { "type": "input_image", "image_url": agent_uri }
                ]
            }
        })
        .to_string();
        // L3: Compacted duplicate checkpoint (MUST become 1x1 placeholder in all modes!)
        let l3 = serde_json::json!({
            "type": "compacted",
            "payload": {
                "replacement_history": [
                    { "type": "input_image", "image_url": agent_uri }
                ]
            }
        })
        .to_string();
        // L4: Raw base64 imageGeneration PNG
        let l4 = serde_json::json!({
            "type": "event_msg",
            "payload": {
                "type": "item_completed",
                "item": { "type": "imageGeneration", "result": agent_png_b64 }
            }
        })
        .to_string();

        // Cutoff right after L2 + '\n'
        let old_cutoff = (l0.len() + 1 + l1.len() + 1 + l2.len() + 1) as u64;
        let seg1_content = format!("{l0}\n{l1}\n{l2}\n{l3}\n{l4}\n");
        let seg1_path = sess_dir.join(format!("rollout-2026-12-16T00-00-00-{tid}.jsonl"));
        fs::write(&seg1_path, seg1_content.as_bytes()).unwrap();

        let seg2_l0 = serde_json::json!({
            "type": "session_meta",
            "payload": {
                "id": tid,
                "history_mode": "paginated",
                "history_base": {
                    "thread_id": tid,
                    "end_ordinal_exclusive": 3,
                    "end_byte_offset": old_cutoff
                }
            }
        })
        .to_string();
        let seg2_path =
            sess_dir.join(format!("rollout-2026-12-16T01-00-00-{tid}_{seg2}.jsonl.zst"));
        let mut enc = zstd::stream::write::Encoder::new(Vec::new(), 3).unwrap();
        enc.write_all(format!("{seg2_l0}\n").as_bytes()).unwrap();
        fs::write(&seg2_path, enc.finish().unwrap()).unwrap();

        (seg1_path, seg2_path, user_uri, agent_uri, agent_png_b64, old_cutoff)
    }

    #[test]
    fn smart_mode_preserves_user_images_strips_compacted_and_remaps_paginated_lineage() {
        let dir = tempfile::tempdir().unwrap();
        let (seg1_path, seg2_path, user_uri, _agent_uri, _agent_raw, old_cutoff) =
            build_two_segment_fixture(dir.path());
        let orig_seg1 = fs::read_to_string(&seg1_path).unwrap();

        let opts = CompactOptions {
            mode: CompactMode::Smart,
            max_dim: 512,
            jpeg_quality: 65,
            dry_run: false,
            include_sqlite: false,
            backup_dir: Some(dir.path().join("backups")),
            archive_dir: None,
            min_file_bytes: 0,
            allow_while_running: true,
            preserve_user_images: true,
            older_than_days: None,
        };

        let report = compact_codex(dir.path(), &opts).unwrap();
        assert_eq!(report.files_modified, 2);
        assert_eq!(report.user_images_preserved, 1);
        assert_eq!(report.compacted_images_stripped, 1);
        assert_eq!(report.agent_images_compacted, 2);
        assert!(report.bytes_saved > 0);
        assert!(report.outcomes.iter().all(|o| o.text_hash_verified));

        let new_seg1 = fs::read_to_string(&seg1_path).unwrap();
        let lines: Vec<&str> = new_seg1.split('\n').collect();

        // L1 user image MUST be untouched byte-for-byte
        let l1: Value = serde_json::from_str(lines[1]).unwrap();
        assert_eq!(l1["payload"]["content"][1]["image_url"].as_str().unwrap(), user_uri);

        // L2 agent tool output MUST be a smaller JPEG thumbnail
        let l2: Value = serde_json::from_str(lines[2]).unwrap();
        assert!(l2["payload"]["output"][0]["image_url"]
            .as_str()
            .unwrap()
            .starts_with("data:image/jpeg;base64,"));

        // L3 compacted checkpoint MUST be 1x1 placeholder
        let l3: Value = serde_json::from_str(lines[3]).unwrap();
        assert_eq!(
            l3["payload"]["replacement_history"][0]["image_url"].as_str().unwrap(),
            PLACEHOLDER_1X1_PNG_URI
        );

        // L4 raw base64 imageGeneration MUST preserve PNG magic bytes
        let l4: Value = serde_json::from_str(lines[4]).unwrap();
        let new_raw = l4["payload"]["item"]["result"].as_str().unwrap();
        assert!(new_raw.starts_with("iVBORw0KGgo"));
        assert!(new_raw.len() > PLACEHOLDER_1X1_PNG_RAW.len());

        // Segment 2 lineage offset MUST match exact new byte offset
        let expected_new_cutoff =
            (lines[0].len() + 1 + lines[1].len() + 1 + lines[2].len() + 1) as u64;
        assert!(expected_new_cutoff < old_cutoff);
        let mut dec = zstd::stream::read::Decoder::new(fs::File::open(&seg2_path).unwrap()).unwrap();
        let mut seg2_str = String::new();
        dec.read_to_string(&mut seg2_str).unwrap();
        let new_seg2_l0: Value = serde_json::from_str(seg2_str.trim()).unwrap();
        assert_eq!(
            new_seg2_l0["payload"]["history_base"]["end_byte_offset"]
                .as_u64()
                .unwrap(),
            expected_new_cutoff
        );

        // Byte-exact rollback via RestoreManifest
        let manifest = report.backup_manifest.unwrap();
        assert_eq!(restore_from_manifest(&manifest).unwrap(), 2);
        assert_eq!(fs::read_to_string(&seg1_path).unwrap(), orig_seg1);
    }

    #[test]
    fn strip_agent_mode_preserves_user_image_and_strips_agent_media_to_placeholder() {
        let dir = tempfile::tempdir().unwrap();
        let (seg1_path, _seg2_path, user_uri, _agent_uri, _agent_raw, _old_cutoff) =
            build_two_segment_fixture(dir.path());

        let opts = CompactOptions {
            mode: CompactMode::StripAgent,
            dry_run: false,
            backup_dir: Some(dir.path().join("backups")),
            min_file_bytes: 0,
            allow_while_running: true,
            preserve_user_images: true,
            ..Default::default()
        };

        let report = compact_codex(dir.path(), &opts).unwrap();
        assert_eq!(report.user_images_preserved, 1);
        assert_eq!(report.compacted_images_stripped, 1);
        assert_eq!(report.agent_images_compacted, 2);

        let new_seg1 = fs::read_to_string(&seg1_path).unwrap();
        let lines: Vec<&str> = new_seg1.split('\n').collect();
        let l1: Value = serde_json::from_str(lines[1]).unwrap();
        let l2: Value = serde_json::from_str(lines[2]).unwrap();
        let l3: Value = serde_json::from_str(lines[3]).unwrap();
        let l4: Value = serde_json::from_str(lines[4]).unwrap();

        assert_eq!(l1["payload"]["content"][1]["image_url"].as_str().unwrap(), user_uri);
        assert_eq!(
            l2["payload"]["output"][0]["image_url"].as_str().unwrap(),
            PLACEHOLDER_1X1_PNG_URI
        );
        assert_eq!(
            l3["payload"]["replacement_history"][0]["image_url"].as_str().unwrap(),
            PLACEHOLDER_1X1_PNG_URI
        );
        assert_eq!(
            l4["payload"]["item"]["result"].as_str().unwrap(),
            PLACEHOLDER_1X1_PNG_RAW
        );
    }

    #[test]
    fn archive_mode_dedups_blobs_and_unarchive_restores_exact_pixels_and_lineage() {
        let dir = tempfile::tempdir().unwrap();
        let (seg1_path, seg2_path, user_uri, agent_uri, agent_raw, _old_cutoff) =
            build_two_segment_fixture(dir.path());
        let archive_dir = dir.path().join("cold-archive");

        let opts = CompactOptions {
            mode: CompactMode::Archive,
            max_dim: 512,
            jpeg_quality: 65,
            dry_run: false,
            archive_dir: Some(archive_dir.clone()),
            min_file_bytes: 0,
            allow_while_running: true,
            preserve_user_images: true,
            ..Default::default()
        };

        let report = compact_codex(dir.path(), &opts).unwrap();
        assert!(report.backup_manifest.is_none(), "archive mode uses blob store instead of full duplicate backup");
        let am = report.archive_manifest.expect("archive_manifest.json created");
        // agent_uri appeared twice (L2 & L3) -> deduplicated to 1 blob + agent_raw (L4) -> 2 unique blobs total!
        assert_eq!(report.archive_unique_blobs, 2);

        // Now unarchive and verify 100% original pixels AND lineage offset are restored!
        let restored = unarchive_codex(&am).unwrap();
        assert_eq!(restored, 2);

        let restored_seg1 = fs::read_to_string(&seg1_path).unwrap();
        let lines: Vec<&str> = restored_seg1.split('\n').collect();
        let l1: Value = serde_json::from_str(lines[1]).unwrap();
        let l2: Value = serde_json::from_str(lines[2]).unwrap();
        let l3: Value = serde_json::from_str(lines[3]).unwrap();
        let l4: Value = serde_json::from_str(lines[4]).unwrap();
        assert_eq!(l1["payload"]["content"][1]["image_url"].as_str().unwrap(), user_uri);
        assert_eq!(l2["payload"]["output"][0]["image_url"].as_str().unwrap(), agent_uri);
        assert_eq!(
            l3["payload"]["replacement_history"][0]["image_url"].as_str().unwrap(),
            agent_uri
        );
        assert_eq!(l4["payload"]["item"]["result"].as_str().unwrap(), agent_raw);

        // Verify Segment 2 lineage offset points to the exact restored byte offset in Segment 1!
        let restored_cutoff =
            (lines[0].len() + 1 + lines[1].len() + 1 + lines[2].len() + 1) as u64;
        let mut dec = zstd::stream::read::Decoder::new(fs::File::open(&seg2_path).unwrap()).unwrap();
        let mut seg2_str = String::new();
        dec.read_to_string(&mut seg2_str).unwrap();
        let restored_seg2_l0: Value = serde_json::from_str(seg2_str.trim()).unwrap();
        assert_eq!(
            restored_seg2_l0["payload"]["history_base"]["end_byte_offset"]
                .as_u64()
                .unwrap(),
            restored_cutoff
        );
    }

    #[test]
    fn older_than_days_skips_recent_threads_cleanly() {
        let dir = tempfile::tempdir().unwrap();
        let (_seg1_path, _seg2_path, _, _, _, _) = build_two_segment_fixture(dir.path());
        let opts = CompactOptions {
            mode: CompactMode::Smart,
            dry_run: true,
            min_file_bytes: 0,
            older_than_days: Some(7),
            ..Default::default()
        };
        let report = compact_codex(dir.path(), &opts).unwrap();
        assert_eq!(report.files_skipped_recent, 2);
        assert_eq!(report.files_modified, 0);
    }
}
