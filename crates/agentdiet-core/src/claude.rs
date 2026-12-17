use anyhow::{Context, Result};
use chrono::Utc;
use memchr::memmem;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

use crate::codex::{
    ArchiveFileEntry, ArchiveManifest, ArchiveReplacement, RecordMediaClass, action_for_record,
    unarchive_codex,
};
use crate::guard::{
    BackupEntry, GuardError, RestoreManifest, atomic_replace_in_place, atomic_replace_with_backup,
    check_disk_space_for_backup, find_running_process, sha256_bytes, write_manifest_atomic,
};
use crate::protocol::{CompactMode, CompactOptions, CompactReport, FileCompactOutcome};
use crate::scanner::mtime_days_ago;
use crate::transcode::{
    ImageTranscoder, ImageTransformAction, PLACEHOLDER_1X1_PNG_RAW, detect_raw_b64_image,
    is_data_image_uri,
};

fn escape_json_pointer_token(token: &str) -> String {
    token.replace('~', "~0").replace('/', "~1")
}

fn archive_blob_path(archive_dir: &Path, sha256: &str) -> PathBuf {
    let prefix = &sha256[..2.min(sha256.len())];
    archive_dir
        .join("blobs")
        .join(prefix)
        .join(format!("{sha256}.zst"))
}

fn is_anthropic_base64_image(obj: &serde_json::Map<String, Value>) -> bool {
    if obj.get("type").and_then(|v| v.as_str()) != Some("image") {
        return false;
    }
    let Some(src) = obj.get("source").and_then(|v| v.as_object()) else {
        return false;
    };
    src.get("type").and_then(|v| v.as_str()) == Some("base64")
        && src.get("data").and_then(|v| v.as_str()).is_some()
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

/// Canonicalize a Claude Code JSON record while masking image data & media_type
/// so we can mathematically prove ZERO conversation text, code, UUIDs, or tool args changed.
fn canonical_non_image_claude_json(v: &Value) -> Value {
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
        Value::Array(arr) => {
            Value::Array(arr.iter().map(canonical_non_image_claude_json).collect())
        }
        Value::Object(map) => {
            if is_anthropic_base64_image(map) {
                let mut src_out = serde_json::Map::new();
                if let Some(src) = map.get("source").and_then(|s| s.as_object()) {
                    let mut skeys: Vec<&String> = src.keys().collect();
                    skeys.sort();
                    for k in skeys {
                        if k == "data" {
                            src_out.insert(k.clone(), Value::String("<ANTHROPIC_IMG>".into()));
                        } else if k == "media_type" {
                            src_out.insert(k.clone(), Value::String("<MIME>".into()));
                        } else {
                            src_out.insert(k.clone(), canonical_non_image_claude_json(&src[k]));
                        }
                    }
                }
                let mut out = serde_json::Map::new();
                let mut keys: Vec<&String> = map.keys().collect();
                keys.sort();
                for k in keys {
                    if k == "source" {
                        out.insert(k.clone(), Value::Object(src_out.clone()));
                    } else {
                        out.insert(k.clone(), canonical_non_image_claude_json(&map[k]));
                    }
                }
                return Value::Object(out);
            }
            let mut out = serde_json::Map::new();
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            for k in keys {
                out.insert(k.clone(), canonical_non_image_claude_json(&map[k]));
            }
            Value::Object(out)
        }
        other => other.clone(),
    }
}

fn canonical_full_json(v: &Value) -> Value {
    match v {
        Value::Array(arr) => Value::Array(arr.iter().map(canonical_full_json).collect()),
        Value::Object(map) => {
            let mut out = serde_json::Map::new();
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            for k in keys {
                out.insert(k.clone(), canonical_full_json(&map[k]));
            }
            Value::Object(out)
        }
        other => other.clone(),
    }
}

struct ClaudeTransformStats {
    changed: usize,
    raw_b64_changed: usize,
    user_preserved: usize,
    compacted_stripped: usize,
    agent_compacted: usize,
}

impl ClaudeTransformStats {
    fn new() -> Self {
        Self {
            changed: 0,
            raw_b64_changed: 0,
            user_preserved: 0,
            compacted_stripped: 0,
            agent_compacted: 0,
        }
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

/// Determine the initial media class at the root of a Claude Code JSONL record.
/// Note: Because Anthropic's Messages API places `tool_result` blocks inside `"type": "user"`,
/// `transform_claude_value` dynamically narrows `UserPasted` -> `AgentMedia` when entering
/// any `tool_result` block or `toolUseResult` subtree!
fn root_class_for_claude_record(rec: &Value) -> RecordMediaClass {
    let rtype = rec.get("type").and_then(|v| v.as_str()).unwrap_or("");
    let is_sidechain = rec
        .get("isSidechain")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let is_compact_summary = rec
        .get("isCompactSummary")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);

    if rtype == "progress" || is_compact_summary {
        return RecordMediaClass::CompactedCheckpoint;
    }
    if rtype == "user" && !is_sidechain {
        return RecordMediaClass::UserPasted;
    }
    RecordMediaClass::AgentMedia
}

fn transform_claude_value(
    v: &mut Value,
    pointer: &str,
    class: RecordMediaClass,
    opts: &CompactOptions,
    tx: &mut ImageTranscoder,
    stats: &mut ClaudeTransformStats,
    mut archive: Option<&mut ArchiveSink<'_>>,
) -> Result<()> {
    match v {
        Value::Object(map) => {
            // 1. Anthropic structured base64 image block:
            //    { "type": "image", "source": { "type": "base64", "media_type": "image/png", "data": "..." } }
            if is_anthropic_base64_image(map) {
                let action = action_for_record(class, opts);
                let orig_data = map["source"]["data"]
                    .as_str()
                    .unwrap_or_default()
                    .to_string();
                let orig_mt = map["source"]
                    .get("media_type")
                    .and_then(|m| m.as_str())
                    .unwrap_or("image/png")
                    .to_string();

                if action == ImageTransformAction::KeepOriginal {
                    if class == RecordMediaClass::UserPasted {
                        stats.user_preserved += 1;
                    }
                    return Ok(());
                }

                let (new_data, new_mt, changed) =
                    tx.transform_anthropic_image(&orig_data, &orig_mt, action);
                if changed {
                    if let Some(ref mut sink) = archive {
                        sink.record_original(format!("{pointer}/source/data"), &orig_data)?;
                        if new_mt != orig_mt && map["source"].get("media_type").is_some() {
                            sink.record_original(format!("{pointer}/source/media_type"), &orig_mt)?;
                        }
                    }
                    if let Some(src_obj) = map.get_mut("source").and_then(|s| s.as_object_mut()) {
                        src_obj.insert("data".into(), Value::String(new_data));
                        if src_obj.contains_key("media_type") {
                            src_obj.insert("media_type".into(), Value::String(new_mt));
                        }
                    }
                    stats.changed += 1;
                    stats.raw_b64_changed += 1;
                    match class {
                        RecordMediaClass::CompactedCheckpoint => stats.compacted_stripped += 1,
                        RecordMediaClass::AgentMedia | RecordMediaClass::UserPasted => {
                            stats.agent_compacted += 1
                        }
                    }
                }
                return Ok(());
            }

            // 2. Narrow UserPasted -> AgentMedia when entering a `tool_result` block
            let child_class = if class == RecordMediaClass::UserPasted
                && map.get("type").and_then(|t| t.as_str()) == Some("tool_result")
            {
                RecordMediaClass::AgentMedia
            } else {
                class
            };

            let keys: Vec<String> = map.keys().cloned().collect();
            for k in keys {
                // `toolUseResult` / `progress` fields on a user record are always tool/agent artifacts, not user-pasted images.
                let field_class = if child_class == RecordMediaClass::UserPasted
                    && (k == "toolUseResult" || k == "progress")
                {
                    RecordMediaClass::AgentMedia
                } else {
                    child_class
                };
                if let Some(val) = map.get_mut(&k) {
                    let child_ptr = format!("{pointer}/{}", escape_json_pointer_token(&k));
                    transform_claude_value(
                        val,
                        &child_ptr,
                        field_class,
                        opts,
                        tx,
                        stats,
                        archive.as_deref_mut(),
                    )?;
                }
            }
        }
        Value::Array(arr) => {
            for (idx, item) in arr.iter_mut().enumerate() {
                let child_ptr = format!("{pointer}/{idx}");
                transform_claude_value(
                    item,
                    &child_ptr,
                    class,
                    opts,
                    tx,
                    stats,
                    archive.as_deref_mut(),
                )?;
            }
        }
        Value::String(s) => {
            let action = action_for_record(class, opts);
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
                    stats.changed += 1;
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
                    stats.changed += 1;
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
        _ => {}
    }
    Ok(())
}

/// Derive a session-family key so a parent `<uuid>.jsonl` and its `<uuid>/subagents/*.jsonl`
/// share the same recency gate under `--older-than-days`.
fn session_family_key(path: &Path, projects_root: &Path) -> String {
    let rel = path.strip_prefix(projects_root).unwrap_or(path);
    let comps: Vec<String> = rel
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    if comps.len() >= 2 {
        let proj = &comps[0];
        let second = comps[1].strip_suffix(".jsonl").unwrap_or(&comps[1]);
        format!("{proj}/{second}")
    } else {
        path.to_string_lossy().into_owned()
    }
}

/// Losslessly compact Claude Code session transcripts (`~/.claude/projects/**/*.jsonl`) with:
/// - Three-tier policy (`Smart` / `StripAgent` / `Archive`)
/// - Block-level user image protection (keeps user-pasted images in `message.content[]` untouched
///   while compacting `tool_result` / `progress` / subagent screenshots)
/// - Automatic Anthropic `source.media_type` sync (`image/jpeg` for thumbnails, `image/png` for 1x1)
/// - Session-family-safe `--older-than-days` filtering
/// - SIMD `memmem` zero-copy fast path for non-image lines + per-line non-image SHA-256 verification
/// - Atomic backup (`RestoreManifest`) or deduplicated cold blob store (`ArchiveManifest`, restorable via `unarchive_claude`)
pub fn compact_claude(claude_home: &Path, opts: &CompactOptions) -> Result<CompactReport> {
    compact_claude_with_progress(claude_home, opts, None)
}

pub fn compact_claude_with_progress(
    claude_home: &Path,
    opts: &CompactOptions,
    on_progress: Option<&dyn Fn(usize, usize, &Path, u64)>,
) -> Result<CompactReport> {
    if !opts.dry_run && !opts.allow_while_running {
        if let Some(proc_info) =
            find_running_process("Claude.app").or_else(|| find_running_process("claude"))
        {
            return Err(GuardError::AppRunning(format!("Claude ({proc_info})")).into());
        }
    }

    let projects_dir = claude_home.join("projects");
    let mut candidate_files = Vec::new();
    if projects_dir.exists() {
        for entry in WalkDir::new(&projects_dir)
            .follow_links(false)
            .into_iter()
            .flatten()
        {
            if !entry.file_type().is_file() {
                continue;
            }
            let p = entry.path();
            if p.extension().and_then(|e| e.to_str()) == Some("jsonl") {
                candidate_files.push(p.to_path_buf());
            }
        }
    }
    candidate_files.sort();

    // Session-family recency gate for `--older-than-days`
    let recent_files: HashSet<PathBuf> = match opts.older_than_days {
        Some(days) if days > 0 => {
            let mut min_age_by_family: HashMap<String, u64> = HashMap::new();
            for p in &candidate_files {
                let key = session_family_key(p, &projects_dir);
                let age = mtime_days_ago(p).unwrap_or(0);
                min_age_by_family
                    .entry(key)
                    .and_modify(|m| *m = (*m).min(age))
                    .or_insert(age);
            }
            candidate_files
                .iter()
                .filter(|p| {
                    let key = session_family_key(p, &projects_dir);
                    min_age_by_family.get(&key).copied().unwrap_or(0) < days
                })
                .cloned()
                .collect()
        }
        _ => HashSet::new(),
    };

    let ts = Utc::now().format("%Y%m%dT%H%M%SZ").to_string();
    let backup_dir = opts
        .backup_dir
        .clone()
        .unwrap_or_else(|| claude_home.join(".agentdiet-backups").join(&ts));
    let archive_dir = opts
        .archive_dir
        .clone()
        .unwrap_or_else(|| claude_home.join(".agentdiet-archive").join(&ts));

    if !opts.dry_run && opts.mode != CompactMode::Archive {
        let est_backup_bytes: u64 = candidate_files
            .iter()
            .filter(|p| !recent_files.contains(*p))
            .filter_map(|p| fs::metadata(p).ok().map(|m| m.len()))
            .filter(|&sz| sz >= opts.min_file_bytes)
            .sum();
        check_disk_space_for_backup(&backup_dir, est_backup_bytes)?;
    }
    let total_candidates = candidate_files.len();
    let manifest_created_at = Utc::now();
    let mut processed_idx: usize = 0;

    let mut shared_tx = ImageTranscoder::new(opts.max_dim, opts.jpeg_quality);

    // SIMD finders for Anthropic base64 image blocks and data URIs
    let find_b64_src = memmem::Finder::new(b"\"base64\"");
    let find_data_uri = memmem::Finder::new(b"data:image/");
    let find_raw_png = memmem::Finder::new(b"iVBORw0KGgo");
    let find_raw_jpg = memmem::Finder::new(b"/9j/");
    let has_img_needle = |buf: &[u8]| -> bool {
        find_b64_src.find(buf).is_some()
            || find_data_uri.find(buf).is_some()
            || find_raw_png.find(buf).is_some()
            || find_raw_jpg.find(buf).is_some()
    };

    let mut outcomes = Vec::new();
    let mut backup_entries: Vec<BackupEntry> = Vec::new();
    let mut archive_blob_sizes: HashMap<String, u64> = HashMap::new();
    let mut archive_file_entries: Vec<ArchiveFileEntry> = Vec::new();

    let mut total_orig: u64 = 0;
    let mut total_comp: u64 = 0;
    let mut files_modified: usize = 0;
    let mut files_skipped_recent: usize = 0;
    let mut total_user_preserved: usize = 0;
    let mut total_compacted_stripped: usize = 0;
    let mut total_agent_compacted: usize = 0;

    for path in &candidate_files {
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
        if orig_disk_size < opts.min_file_bytes {
            continue;
        }

        let raw_bytes = fs::read(path).with_context(|| format!("read {}", path.display()))?;
        if !has_img_needle(&raw_bytes) {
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
        let mut stats = ClaudeTransformStats::new();
        let mut orig_hasher = Sha256::new();
        let mut new_hasher = Sha256::new();
        let mut orig_full_hasher = Sha256::new();
        let mut file_replacements: Vec<ArchiveReplacement> = Vec::new();

        let mut out_raw = Vec::with_capacity(raw_bytes.len().min(8 * 1024 * 1024));
        let raw_lines: Vec<&[u8]> = raw_bytes.split(|&b| b == b'\n').collect();
        let last_idx = raw_lines.len().saturating_sub(1);

        for (idx, line_b) in raw_lines.iter().enumerate() {
            let has_nl = idx < last_idx;
            if line_b.is_empty() {
                if has_nl {
                    out_raw.push(b'\n');
                }
                continue;
            }

            // SIMD zero-copy passthrough on non-image lines (idx > 0 matches unarchive_codex L0/RAW convention)
            if idx > 0 && !has_img_needle(line_b) {
                if opts.mode == CompactMode::Archive {
                    orig_full_hasher.update(b"RAW:");
                    orig_full_hasher.update(line_b);
                }
                out_raw.extend_from_slice(line_b);
                if has_nl {
                    out_raw.push(b'\n');
                }
                continue;
            }

            let out_line: Vec<u8> = match serde_json::from_slice::<Value>(line_b) {
                Ok(mut rec) => {
                    let orig_full_bytes = if opts.mode == CompactMode::Archive {
                        Some(serde_json::to_vec(&canonical_full_json(&rec)).unwrap_or_default())
                    } else {
                        None
                    };
                    let orig_canon = serde_json::to_vec(&canonical_non_image_claude_json(&rec))
                        .unwrap_or_default();

                    let changed_before = stats.changed;
                    let root_class = root_class_for_claude_record(&rec);

                    if opts.mode == CompactMode::Archive {
                        let mut sink = ArchiveSink {
                            archive_dir: &archive_dir,
                            dry_run: opts.dry_run,
                            blob_sizes: &mut archive_blob_sizes,
                            line_index: idx,
                            file_replacements: &mut file_replacements,
                        };
                        transform_claude_value(
                            &mut rec,
                            "",
                            root_class,
                            opts,
                            &mut shared_tx,
                            &mut stats,
                            Some(&mut sink),
                        )?;
                    } else {
                        transform_claude_value(
                            &mut rec,
                            "",
                            root_class,
                            opts,
                            &mut shared_tx,
                            &mut stats,
                            None,
                        )?;
                    }

                    if stats.changed > changed_before {
                        orig_hasher.update(&orig_canon);
                        let new_canon = serde_json::to_vec(&canonical_non_image_claude_json(&rec))
                            .unwrap_or_default();
                        new_hasher.update(&new_canon);
                        if let Some(ref full_b) = orig_full_bytes {
                            orig_full_hasher.update(b"JSON:");
                            orig_full_hasher.update(full_b);
                        }
                        serde_json::to_vec(&rec).unwrap_or_else(|_| line_b.to_vec())
                    } else {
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
                    line_b.to_vec()
                }
            };

            out_raw.extend_from_slice(&out_line);
            if has_nl {
                out_raw.push(b'\n');
            }
        }

        let text_verified = orig_hasher.finalize() == new_hasher.finalize();
        if !text_verified {
            return Err(GuardError::TextIntegrityMismatch(path.display().to_string()).into());
        }

        let compacted_disk_size = out_raw.len() as u64;
        let should_write = stats.changed > 0 && compacted_disk_size < orig_disk_size;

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
            if opts.mode == CompactMode::Archive {
                archive_file_entries.push(ArchiveFileEntry {
                    path: path.clone(),
                    original_canonical_sha256: hex::encode(orig_full_hasher.finalize()),
                    replacements: file_replacements,
                });
                if !opts.dry_run {
                    atomic_replace_in_place(path, &out_raw)?;
                    let mpath = archive_dir.join("archive_manifest.json");
                    let partial = ArchiveManifest {
                        schema_version: 1,
                        created_at: manifest_created_at,
                        provider: "claude".into(),
                        archive_dir: archive_dir.clone(),
                        unique_blobs: archive_blob_sizes.len(),
                        total_blob_bytes: archive_blob_sizes.values().sum(),
                        files: archive_file_entries.clone(),
                        sqlite_backup: None,
                    };
                    fs::create_dir_all(&archive_dir)?;
                    atomic_replace_in_place(&mpath, &serde_json::to_vec_pretty(&partial)?)?;
                }
            } else if !opts.dry_run {
                let entry = atomic_replace_with_backup(path, &out_raw, &backup_dir)?;
                backup_entries.push(entry);
                let mpath = backup_dir.join("restore_manifest.json");
                let partial = RestoreManifest {
                    created_at: manifest_created_at,
                    provider: "claude".into(),
                    entries: backup_entries.clone(),
                };
                write_manifest_atomic(&mpath, &partial)?;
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
            images_total: stats.changed,
            images_unique: shared_tx.unique_count().saturating_sub(unique_before),
            raw_b64_images: stats.raw_b64_changed,
            user_images_preserved: stats.user_preserved,
            compacted_images_stripped: stats.compacted_stripped,
            agent_images_compacted: stats.agent_compacted,
            lineage_remapped: None,
            text_hash_verified: text_verified,
            modified: should_write,
        });
    }

    let backup_manifest = if !opts.dry_run && !backup_entries.is_empty() {
        let manifest_path = backup_dir.join("restore_manifest.json");
        let manifest = RestoreManifest {
            created_at: manifest_created_at,
            provider: "claude".into(),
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
                provider: "claude".into(),
                archive_dir: archive_dir.clone(),
                unique_blobs: archive_unique_blobs,
                total_blob_bytes: archive_blob_bytes,
                files: archive_file_entries,
                sqlite_backup: None,
            };
            atomic_replace_in_place(&manifest_path, &serde_json::to_vec_pretty(&manifest)?)?;
            Some(manifest_path)
        } else {
            None
        };

    Ok(CompactReport {
        provider: "claude".into(),
        mode: opts.mode,
        dry_run: opts.dry_run,
        preserve_user_images: opts.preserve_user_images,
        older_than_days: opts.older_than_days,
        files_scanned: outcomes.len(),
        files_skipped_recent,
        files_modified,
        original_bytes: total_orig,
        compacted_bytes: total_comp,
        bytes_saved: total_orig.saturating_sub(total_comp),
        user_images_preserved: total_user_preserved,
        compacted_images_stripped: total_compacted_stripped,
        agent_images_compacted: total_agent_compacted,
        sqlite_before_bytes: None,
        sqlite_after_bytes: None,
        sqlite_rows_compacted: 0,
        sqlite_projection_updated: 0,
        backup_manifest,
        archive_manifest,
        archive_unique_blobs,
        archive_blob_bytes,
        outcomes,
    })
}

/// Restore 100% original pixels and MIME `media_type` fields from a Claude `archive_manifest.json`.
pub fn unarchive_claude(manifest_path: &Path) -> Result<usize> {
    unarchive_codex(manifest_path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::guard::restore_from_manifest;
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

    fn build_claude_fixture(dir: &Path) -> (PathBuf, String, String) {
        let proj = dir.join("projects/-Users-alice-app");
        fs::create_dir_all(&proj).unwrap();

        let user_png = sample_png_b64(1);
        let tool_png = sample_png_b64(2);

        // L0: Real user prompt with user-pasted image (MUST be untouched!)
        let l0 = serde_json::json!({
            "type": "user",
            "isSidechain": false,
            "uuid": "u-1",
            "message": {
                "role": "user",
                "content": [
                    { "type": "text", "text": "Fix this layout\u{2028}bug please" },
                    {
                        "type": "image",
                        "source": {
                            "type": "base64",
                            "media_type": "image/png",
                            "data": user_png
                        }
                    }
                ]
            }
        })
        .to_string();

        // L1: Claude Code tool_result (still top-level type=="user", MUST be classified as AgentMedia!)
        let l1 = serde_json::json!({
            "type": "user",
            "isSidechain": false,
            "parentUuid": "u-1",
            "uuid": "u-2",
            "message": {
                "role": "user",
                "content": [
                    {
                        "type": "tool_result",
                        "tool_use_id": "toolu_01",
                        "content": [
                            { "type": "text", "text": "Screenshot captured" },
                            {
                                "type": "image",
                                "source": {
                                    "type": "base64",
                                    "media_type": "image/png",
                                    "data": tool_png
                                }
                            }
                        ]
                    }
                ]
            }
        })
        .to_string();

        // L2: Streaming progress snapshot duplicating tool screenshot (MUST be 1x1 stripped!)
        let l2 = serde_json::json!({
            "type": "progress",
            "parentUuid": "u-2",
            "uuid": "p-3",
            "data": {
                "message": {
                    "content": [
                        {
                            "type": "image",
                            "source": {
                                "type": "base64",
                                "media_type": "image/png",
                                "data": tool_png
                            }
                        }
                    ]
                }
            }
        })
        .to_string();

        let session_path = proj.join("11111111-2222-3333-4444-555555555555.jsonl");
        fs::write(&session_path, format!("{l0}\n{l1}\n{l2}\n")).unwrap();
        (session_path, user_png, tool_png)
    }

    #[test]
    fn claude_smart_mode_preserves_user_image_updates_mime_and_strips_progress() {
        let dir = tempfile::tempdir().unwrap();
        let (session_path, user_png, _tool_png) = build_claude_fixture(dir.path());
        let orig = fs::read_to_string(&session_path).unwrap();

        let opts = CompactOptions {
            mode: CompactMode::Smart,
            max_dim: 512,
            jpeg_quality: 65,
            dry_run: false,
            backup_dir: Some(dir.path().join("backups")),
            min_file_bytes: 0,
            allow_while_running: true,
            preserve_user_images: true,
            ..Default::default()
        };

        let report = compact_claude(dir.path(), &opts).unwrap();
        assert_eq!(report.files_modified, 1);
        assert_eq!(report.user_images_preserved, 1);
        assert_eq!(report.compacted_images_stripped, 1);
        assert_eq!(report.agent_images_compacted, 1);
        assert!(report.bytes_saved > 0);

        let updated = fs::read_to_string(&session_path).unwrap();
        let lines: Vec<&str> = updated.split('\n').collect();

        // L0 user-pasted image MUST stay original PNG untouched
        let l0: Value = serde_json::from_str(lines[0]).unwrap();
        assert_eq!(l0["message"]["content"][1]["source"]["media_type"], "image/png");
        assert_eq!(l0["message"]["content"][1]["source"]["data"], user_png);

        // L1 tool_result image MUST be JPEG thumbnail with UPDATED media_type == "image/jpeg"!
        let l1: Value = serde_json::from_str(lines[1]).unwrap();
        assert_eq!(
            l1["message"]["content"][0]["content"][1]["source"]["media_type"],
            "image/jpeg"
        );
        let new_jpeg_b64 = l1["message"]["content"][0]["content"][1]["source"]["data"]
            .as_str()
            .unwrap();
        assert!(new_jpeg_b64.starts_with("/9j/"));

        // L2 progress duplicate MUST be 1x1 PNG placeholder with media_type == "image/png"
        let l2: Value = serde_json::from_str(lines[2]).unwrap();
        assert_eq!(
            l2["data"]["message"]["content"][0]["source"]["media_type"],
            "image/png"
        );
        assert_eq!(
            l2["data"]["message"]["content"][0]["source"]["data"],
            PLACEHOLDER_1X1_PNG_RAW
        );

        // Byte-exact rollback
        let manifest = report.backup_manifest.unwrap();
        assert_eq!(restore_from_manifest(&manifest).unwrap(), 1);
        assert_eq!(fs::read_to_string(&session_path).unwrap(), orig);
    }

    #[test]
    fn claude_strip_agent_and_archive_unarchive_restore_exact_pixels_and_mime() {
        let dir = tempfile::tempdir().unwrap();
        let (session_path, user_png, tool_png) = build_claude_fixture(dir.path());

        // 1. Archive mode
        let opts = CompactOptions {
            mode: CompactMode::Archive,
            max_dim: 512,
            jpeg_quality: 65,
            dry_run: false,
            archive_dir: Some(dir.path().join("claude-archive")),
            min_file_bytes: 0,
            allow_while_running: true,
            preserve_user_images: true,
            ..Default::default()
        };
        let report = compact_claude(dir.path(), &opts).unwrap();
        // tool_png appeared twice (L1 tool_result + L2 progress) -> 1 deduplicated image blob + 1 small "image/png" MIME blob!
        let am = report.archive_manifest.expect("archive manifest created");
        assert!(report.bytes_saved > 0);

        // Verify L1 was converted to image/jpeg before unarchiving
        let comp_lines: Vec<String> = fs::read_to_string(&session_path)
            .unwrap()
            .lines()
            .map(String::from)
            .collect();
        let comp_l1: Value = serde_json::from_str(&comp_lines[1]).unwrap();
        assert_eq!(
            comp_l1["message"]["content"][0]["content"][1]["source"]["media_type"],
            "image/jpeg"
        );

        // 2. Unarchive restores EXACT original PNG pixels AND restores media_type back to "image/png"!
        assert_eq!(unarchive_claude(&am).unwrap(), 1);
        let rest_lines: Vec<String> = fs::read_to_string(&session_path)
            .unwrap()
            .lines()
            .map(String::from)
            .collect();
        let r0: Value = serde_json::from_str(&rest_lines[0]).unwrap();
        let r1: Value = serde_json::from_str(&rest_lines[1]).unwrap();
        let r2: Value = serde_json::from_str(&rest_lines[2]).unwrap();
        assert_eq!(r0["message"]["content"][1]["source"]["data"], user_png);
        assert_eq!(
            r1["message"]["content"][0]["content"][1]["source"]["media_type"],
            "image/png"
        );
        assert_eq!(
            r1["message"]["content"][0]["content"][1]["source"]["data"],
            tool_png
        );
        assert_eq!(
            r2["data"]["message"]["content"][0]["source"]["data"],
            tool_png
        );

        // 3. StripAgent mode replaces L1 tool_result with 1x1 PNG while keeping L0 user image
        let strip_opts = CompactOptions {
            mode: CompactMode::StripAgent,
            dry_run: false,
            backup_dir: Some(dir.path().join("strip-bak")),
            min_file_bytes: 0,
            allow_while_running: true,
            preserve_user_images: true,
            ..Default::default()
        };
        let srep = compact_claude(dir.path(), &strip_opts).unwrap();
        assert_eq!(srep.user_images_preserved, 1);
        let strip_lines: Vec<String> = fs::read_to_string(&session_path)
            .unwrap()
            .lines()
            .map(String::from)
            .collect();
        let s0: Value = serde_json::from_str(&strip_lines[0]).unwrap();
        let s1: Value = serde_json::from_str(&strip_lines[1]).unwrap();
        assert_eq!(s0["message"]["content"][1]["source"]["data"], user_png);
        assert_eq!(
            s1["message"]["content"][0]["content"][1]["source"]["media_type"],
            "image/png"
        );
        assert_eq!(
            s1["message"]["content"][0]["content"][1]["source"]["data"],
            PLACEHOLDER_1X1_PNG_RAW
        );
    }
}
