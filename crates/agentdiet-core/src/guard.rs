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

/// Check whether a macOS/Unix process matching `pattern` is currently running.
pub fn is_process_running(pattern: &str) -> bool {
    match Command::new("pgrep").arg("-fl").arg(pattern).output() {
        Ok(out) if out.status.success() => {
            let text = String::from_utf8_lossy(&out.stdout);
            text.lines()
                .any(|l| !l.contains("agentdiet") && !l.trim().is_empty())
        }
        _ => false,
    }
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
        let tmp_path = entry
            .original_path
            .with_extension("agentdiet.restore.tmp");
        fs::write(&tmp_path, &backup_bytes)?;
        fs::rename(&tmp_path, &entry.original_path)?;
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
}
