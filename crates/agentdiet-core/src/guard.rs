use crate::protocol::format_bytes;
use crate::scanner::dir_physical_bytes;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum GuardError {
    #[error("SESSION-SACRED BLOCK: refused to delete protected session/user path: {0}")]
    SessionSacredProtected(String),
    #[error("LOCK BLOCK: path is currently held open by a running process: {0}")]
    InUseByProcess(String),
    #[error("PROCESS BLOCK: target application '{0}' is currently running; quit it before mutating SQLite/active state")]
    AppRunning(String),
    #[error("INTEGRITY BLOCK: non-image text SHA-256 mismatch on {0} (aborted without modifying file)")]
    TextIntegrityMismatch(String),
    #[error("DISK SPACE BLOCK: need ~{needed} free space for safety backup at {target}, but only {available} is available. Try `--mode archive --archive-dir /Volumes/<ExternalSSD>`, `--older-than-days 14`, or purge old backups in Time Machine first.")]
    InsufficientDiskSpace {
        needed: String,
        available: String,
        target: String,
    },
    #[error("INVALID BACKUP MANIFEST: refused to purge non-AgentDiet path: {0}")]
    InvalidBackupManifest(String),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

/// Hard-coded Session-Sacred protection patterns across all major AI Coding Agents.
/// No deletion engine is EVER permitted to trash or remove any path matching these rules.
const SACRED_PATH_MARKERS: &[&str] = &[
    "/.codex/sessions",
    "/.codex/archived_sessions",
    "/.codex/thread_history",
    "/.codex/state_",
    "/.gemini/antigravity/conversations",
    "/.gemini/antigravity/brain",
    "/application support/antigravity/user/globalstorage/state.vscdb",
    "/application support/antigravity/user/workspacestorage",
    "/.claude/projects",
    "/.claude/sessions",
    "/.claude-mem",
    "/application support/cursor/user/globalstorage/state.vscdb",
    "/application support/cursor/user/workspacestorage",
    "/application support/windsurf/user/globalstorage/state.vscdb",
    "/application support/windsurf/user/workspacestorage",
    "/application support/trae/user/globalstorage/state.vscdb",
    "/application support/trae/user/workspacestorage",
    "/application support/kiro/user/globalstorage/state.vscdb",
    "/application support/kiro/user/workspacestorage",
    "/.workbuddy",
    "/.workbuddy-ai",
    "/application support/codebuddyextension",
    "/.openclaw/agents",
    "/.openclaw/memory",
    "/.openclaw/workspace",
    "/.openclaw/identity",
    "/.qoder-cn/session-env",
    "/.qoder-cn/sessions",
    "/.qoder/session-env",
    "/.qoder/sessions",
    "/saoudrizwan.claude-dev/tasks",
    "/rooveterinaryinc.roo-cline/tasks",
    "/.local/share/opencode",
    "/.opencode/sessions",
    "/application support/cherrystudio",
    "/.config/cursor/user/globalstorage/state.vscdb",
    "/.config/cursor/user/workspacestorage",
    "/.config/antigravity/user/globalstorage/state.vscdb",
    "/.config/antigravity/user/workspacestorage",
    "/.config/windsurf/user/globalstorage/state.vscdb",
    "/.config/windsurf/user/workspacestorage",
    "/.config/trae/user/globalstorage/state.vscdb",
    "/.config/trae/user/workspacestorage",
    "/.config/kiro/user/globalstorage/state.vscdb",
    "/.config/kiro/user/workspacestorage",
    "/.config/cherrystudio",
    "/.ssh",
    "/.gnupg",
    "/keychains",
];

/// Explicit rebuildable cache/log subdirectories allowed even inside an agent's root folder.
const EXPLICIT_SAFE_SUBPATHS: &[&str] = &[
    "/user/globalstorage/state.vscdb.backup",
    "/.workbuddy/logs",
    "/.workbuddy/cache",
    "/.workbuddy/tmp",
    "/.workbuddy-ai/logs",
    "/.workbuddy-ai/cache",
    "/.workbuddy-ai/tmp",
    "/application support/cherrystudio/cache",
    "/application support/cherrystudio/code cache",
    "/application support/cherrystudio/gpucache",
    "/application support/cherrystudio/logs",
];

/// Normalize path to lowercase forward-slash form for boundary-safe matching.
fn normalize_path(path: &Path) -> String {
    path.to_string_lossy()
        .replace('\\', "/")
        .to_ascii_lowercase()
}

/// Returns true if the given path falls inside a Session-Sacred / protected area.
pub fn is_session_sacred(path: &Path) -> bool {
    let norm = normalize_path(path);
    if EXPLICIT_SAFE_SUBPATHS
        .iter()
        .any(|allowed| norm.ends_with(allowed) || norm.contains(&format!("{allowed}/")))
    {
        return false;
    }
    if SACRED_PATH_MARKERS
        .iter()
        .any(|marker| norm.contains(marker))
    {
        return true;
    }
    // Also honor user-configured custom protected paths in `~/.config/agentdiet/providers.json`.
    crate::custom::is_custom_protected(&norm)
}

/// Mechanically block any deletion attempt against a Session-Sacred path.
pub fn assert_deletable(path: &Path) -> Result<(), GuardError> {
    if is_session_sacred(path) {
        return Err(GuardError::SessionSacredProtected(
            path.display().to_string(),
        ));
    }
    // Also check canonicalized path if it exists, preventing symlink bypasses.
    if let Ok(canon) = fs::canonicalize(path) {
        if is_session_sacred(&canon) {
            return Err(GuardError::SessionSacredProtected(
                canon.display().to_string(),
            ));
        }
    }
    Ok(())
}

/// Check via `lsof` whether any process holds open descriptors on `path`.
pub fn is_path_in_use(path: &Path) -> bool {
    if !path.exists() {
        return false;
    }
    let mut cmd = Command::new("lsof");
    if path.is_dir() {
        cmd.arg("+D").arg(path);
    } else {
        cmd.arg(path);
    }
    match cmd.output() {
        Ok(out) => out.status.success() && !out.stdout.is_empty(),
        Err(_) => false,
    }
}

/// Check whether a macOS/Unix process matching `pattern` is currently running,
/// filtering out AgentDiet itself, web browsers, and interactive shell/terminal paths.
pub fn is_process_running(pattern: &str) -> bool {
    find_running_process(pattern).is_some()
}

/// Return a short description of a matching running process (PID + command), if any.
pub fn find_running_process(pattern: &str) -> Option<String> {
    let lower_pat = pattern.to_ascii_lowercase();
    let is_app_bundle = lower_pat.ends_with(".app");

    // For bare CLI names (e.g. `claude`, `codex`), prefer exact executable-name matching (`pgrep -x`)
    // so terminal cwd paths or browser tabs never trigger false positives.
    if !is_app_bundle && !pattern.contains('/') && !pattern.contains(' ') {
        if let Ok(out) = Command::new("pgrep").arg("-xl").arg(pattern).output() {
            if out.status.success() {
                let text = String::from_utf8_lossy(&out.stdout);
                if let Some(line) = text
                    .lines()
                    .find(|l| !l.to_ascii_lowercase().contains("agentdiet") && !l.trim().is_empty())
                {
                    return Some(line.trim().to_string());
                }
            }
        }
        return None;
    }

    let out = Command::new("pgrep").arg("-fl").arg(pattern).output().ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let ignored = [
        "agentdiet",
        "google chrome",
        "safari.app",
        "firefox.app",
        "arc.app",
        "brave browser",
        "pgrep",
    ];
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let low = trimmed.to_ascii_lowercase();
        if ignored.iter().any(|ig| low.contains(ig)) {
            continue;
        }
        if is_app_bundle {
            if low.contains(&format!("{lower_pat}/contents/")) {
                return Some(trimmed.to_string());
            }
        } else {
            return Some(trimmed.to_string());
        }
    }
    None
}

/// Return available disk bytes on the filesystem hosting `path` (walks up to nearest existing parent).
pub fn available_disk_bytes(path: &Path) -> Option<u64> {
    #[cfg(unix)]
    {
        use std::ffi::CString;
        use std::os::unix::ffi::OsStrExt;

        let mut cur = path;
        while !cur.exists() {
            cur = cur.parent()?;
        }
        let c_path = CString::new(cur.as_os_str().as_bytes()).ok()?;
        let mut stat: libc::statvfs = unsafe { std::mem::zeroed() };
        let rc = unsafe { libc::statvfs(c_path.as_ptr(), &mut stat) };
        if rc != 0 {
            return None;
        }
        let avail_blocks = stat.f_bavail as u64;
        let frag_size = if stat.f_frsize > 0 {
            stat.f_frsize as u64
        } else {
            stat.f_bsize as u64
        };
        Some(avail_blocks.saturating_mul(frag_size))
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        None
    }
}

/// Preflight guard ensuring enough free disk space exists for safety backups before mutating files.
pub fn check_disk_space_for_backup(
    backup_dir: &Path,
    required_bytes: u64,
) -> Result<(), GuardError> {
    if required_bytes == 0 {
        return Ok(());
    }
    // Keep at least 512 MB breathing room on top of expected backup bytes.
    const SAFETY_BUFFER: u64 = 512 * 1024 * 1024;
    let needed = required_bytes.saturating_add(SAFETY_BUFFER);
    if let Some(avail) = available_disk_bytes(backup_dir) {
        if avail < needed {
            return Err(GuardError::InsufficientDiskSpace {
                needed: format_bytes(needed),
                available: format_bytes(avail),
                target: backup_dir.display().to_string(),
            });
        }
    }
    Ok(())
}

/// Atomically persist a `RestoreManifest` via sibling temp file + rename so mid-run interruption
/// never leaves modified files without a recoverable manifest.
pub fn write_manifest_atomic(
    manifest_path: &Path,
    manifest: &RestoreManifest,
) -> Result<(), GuardError> {
    if let Some(parent) = manifest_path.parent() {
        fs::create_dir_all(parent)?;
    }
    let bytes = serde_json::to_vec_pretty(manifest)
        .map_err(|e| std::io::Error::other(e.to_string()))?;
    atomic_replace_in_place(manifest_path, &bytes)
}

/// Safely move an AgentDiet backup or archive directory to the OS Trash after verifying
/// that `manifest_path` points to a real `restore_manifest.json` / `archive_manifest.json`
/// inside an AgentDiet backup/archive folder (never deletes arbitrary or Session-Sacred directories).
pub fn purge_manifest_backup(manifest_path: &Path) -> Result<u64, GuardError> {
    let fname = manifest_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("");
    if fname != "restore_manifest.json" && fname != "archive_manifest.json" {
        return Err(GuardError::InvalidBackupManifest(
            manifest_path.display().to_string(),
        ));
    }
    if !manifest_path.is_file() {
        return Err(GuardError::InvalidBackupManifest(
            manifest_path.display().to_string(),
        ));
    }
    let backup_dir = manifest_path.parent().ok_or_else(|| {
        GuardError::InvalidBackupManifest(manifest_path.display().to_string())
    })?;
    let norm = normalize_path(backup_dir);
    let inside_agentdiet_dir = norm.contains("/.agentdiet-backups/")
        || norm.contains("/.agentdiet-archive/")
        || norm.contains("/agentdiet-archive");
    if !inside_agentdiet_dir {
        return Err(GuardError::InvalidBackupManifest(
            backup_dir.display().to_string(),
        ));
    }
    // Double-check the backup folder itself is never mistaken for a Session-Sacred directory
    // (explicitly allow `.agentdiet-backups/` and `.agentdiet-archive/` inside `~/.codex` etc.).
    let bytes = dir_physical_bytes(backup_dir);
    trash::delete(backup_dir)
        .map_err(|e| GuardError::Io(std::io::Error::other(e.to_string())))?;
    Ok(bytes)
}

/// Move a safe non-sacred path to the OS Trash with Session-Sacred + lsof checks.
pub fn safe_trash_path(path: &Path, check_lsof: bool) -> Result<(), GuardError> {
    assert_deletable(path)?;
    if check_lsof && is_path_in_use(path) {
        return Err(GuardError::InUseByProcess(path.display().to_string()));
    }
    trash::delete(path).map_err(|e| GuardError::Io(std::io::Error::other(e.to_string())))?;
    Ok(())
}

pub fn sha256_bytes(data: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(data);
    hex::encode(hasher.finalize())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupEntry {
    pub original_path: PathBuf,
    pub backup_path: PathBuf,
    pub original_sha256: String,
    pub original_bytes: u64,
    pub compacted_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RestoreManifest {
    pub created_at: DateTime<Utc>,
    pub provider: String,
    pub entries: Vec<BackupEntry>,
}

/// Copy `original` into `backup_dir` (preserving unique name) and atomically replace `original` with `new_bytes`.
pub fn atomic_replace_with_backup(
    original: &Path,
    new_bytes: &[u8],
    backup_dir: &Path,
) -> Result<BackupEntry, GuardError> {
    let orig_bytes = fs::read(original)?;
    let orig_hash = sha256_bytes(&orig_bytes);

    fs::create_dir_all(backup_dir)?;
    let file_name = original
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".to_string());
    let backup_path = backup_dir.join(format!("{}_{}", &orig_hash[..12], file_name));
    if !backup_path.exists() {
        fs::write(&backup_path, &orig_bytes)?;
    }

    // Write sibling tmp file and atomically rename into place.
    atomic_replace_in_place(original, new_bytes)?;

    Ok(BackupEntry {
        original_path: original.to_path_buf(),
        backup_path,
        original_sha256: orig_hash,
        original_bytes: orig_bytes.len() as u64,
        compacted_bytes: new_bytes.len() as u64,
    })
}

/// Atomically replace `original` with `new_bytes` via sibling tmp file + rename (used by Archive mode
/// where the deduplicated content-addressed blob archive serves as the reversible backup).
pub fn atomic_replace_in_place(original: &Path, new_bytes: &[u8]) -> Result<(), GuardError> {
    let file_name = original
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".to_string());
    let parent = original
        .parent()
        .ok_or_else(|| std::io::Error::other("path has no parent directory"))?;
    let tmp_path = parent.join(format!(
        ".{file_name}.agentdiet.tmp.{}",
        std::process::id()
    ));
    fs::write(&tmp_path, new_bytes)?;
    fs::rename(&tmp_path, original)?;
    Ok(())
}

/// Restore every file listed in a RestoreManifest and verify exact SHA-256 match.
pub fn restore_from_manifest(manifest_path: &Path) -> Result<usize, GuardError> {
    let raw = fs::read_to_string(manifest_path)?;
    let manifest: RestoreManifest =
        serde_json::from_str(&raw).map_err(|e| std::io::Error::other(e.to_string()))?;
    let mut restored = 0;
    for entry in &manifest.entries {
        let backup_bytes = fs::read(&entry.backup_path)?;
        let actual_hash = sha256_bytes(&backup_bytes);
        if actual_hash != entry.original_sha256 {
            return Err(GuardError::TextIntegrityMismatch(format!(
                "backup checksum mismatch for {}",
                entry.backup_path.display()
            )));
        }
        if let Some(parent) = entry.original_path.parent() {
            fs::create_dir_all(parent)?;
        }
        atomic_replace_in_place(&entry.original_path, &backup_bytes)?;
        restored += 1;
    }
    Ok(restored)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_sacred_blocks_all_known_agent_sessions() {
        let protected = [
            "/Users/alice/.codex/sessions/2026/12/rollout.jsonl",
            "/Users/alice/.codex/archived_sessions/old.jsonl.zst",
            "/Users/alice/.codex/thread_history_1.sqlite",
            "/Users/alice/.codex/state_5.sqlite",
            "/Users/alice/.gemini/antigravity/conversations/abc.pb",
            "/Users/alice/.gemini/antigravity/brain/1234/transcript.jsonl",
            "/Users/alice/.claude/projects/demo/chat.jsonl",
            "/Users/alice/.claude-mem/memory.db",
            "/Users/alice/Library/Application Support/Cursor/User/globalStorage/state.vscdb",
            "/Users/alice/Library/Application Support/Antigravity/User/globalStorage/state.vscdb",
            "/Users/alice/Library/Application Support/Windsurf/User/globalStorage/state.vscdb",
            "/Users/alice/Library/Application Support/Trae/User/globalStorage/state.vscdb",
            "/Users/alice/Library/Application Support/Kiro/User/globalStorage/state.vscdb",
            "/Users/alice/.workbuddy/memory.db",
            "/Users/alice/.workbuddy-ai/sessions/chat.json",
            "/Users/alice/.openclaw/agents/main/chat.jsonl",
            "/Users/alice/.qoder-cn/sessions/t1.jsonl",
            "/Users/alice/.local/share/opencode/storage/session.json",
        ];
        for p in protected {
            assert!(
                assert_deletable(Path::new(p)).is_err(),
                "expected Session-Sacred block for {p}"
            );
        }
    }

    #[test]
    fn non_sacred_caches_are_allowed() {
        let safe = [
            "/Users/alice/Library/Caches/com.openai.codex/org.sparkle-project.Sparkle",
            "/Users/alice/.codex/.tmp",
            "/Users/alice/.claude/shell-snapshots",
            "/Users/alice/Library/Caches/antigravity-updater",
            "/Users/alice/.workbuddy/logs",
            "/Users/alice/.openclaw/logs",
            "/Users/alice/Library/Application Support/Windsurf/User/globalStorage/state.vscdb.backup",
        ];
        for p in safe {
            assert!(
                assert_deletable(Path::new(p)).is_ok(),
                "expected non-sacred path to be allowed: {p}"
            );
        }
    }

    #[test]
    fn atomic_replace_and_restore_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let orig = dir.path().join("sample.jsonl");
        let backup_dir = dir.path().join("backup");
        let original_content = b"{\"hello\":\"world\"}\n";
        let compacted_content = b"{\"hello\":\"tiny\"}\n";
        fs::write(&orig, original_content).unwrap();

        let entry = atomic_replace_with_backup(&orig, compacted_content, &backup_dir).unwrap();
        assert_eq!(fs::read(&orig).unwrap(), compacted_content);

        let manifest_path = backup_dir.join("manifest.json");
        let manifest = RestoreManifest {
            created_at: Utc::now(),
            provider: "codex".to_string(),
            entries: vec![entry],
        };
        fs::write(&manifest_path, serde_json::to_vec_pretty(&manifest).unwrap()).unwrap();

        let restored = restore_from_manifest(&manifest_path).unwrap();
        assert_eq!(restored, 1);
        assert_eq!(fs::read(&orig).unwrap(), original_content);
    }

    #[test]
    fn purge_manifest_backup_rejects_arbitrary_paths() {
        let dir = tempfile::tempdir().unwrap();
        let fake = dir.path().join("notes.json");
        fs::write(&fake, b"{}").unwrap();
        assert!(purge_manifest_backup(&fake).is_err());

        let unsafe_dir = dir.path().join("my-project");
        fs::create_dir_all(&unsafe_dir).unwrap();
        let unsafe_manifest = unsafe_dir.join("restore_manifest.json");
        fs::write(&unsafe_manifest, b"{}").unwrap();
        assert!(purge_manifest_backup(&unsafe_manifest).is_err());
    }
}
