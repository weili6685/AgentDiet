use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Strict three-tier safety classification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SafetyTier {
    /// Session-Sacred: local conversation history/text. Mechanically blocked from deletion.
    Protected,
    /// Pure caches, old updaters, previous runtimes, or clean merged/prunable worktrees.
    Safe,
    /// Needs user review: dirty worktrees, not-git experiments, local models, or in-place session media compaction.
    Review,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionKind {
    NeverDelete,
    TrashPath,
    CompactSessionMedia,
    VacuumSqlite,
    GitWorktreePrune,
    OfficialCommand,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Finding {
    pub id: String,
    pub provider: String,
    pub label: String,
    pub path: PathBuf,
    pub physical_bytes: u64,
    pub tier: SafetyTier,
    pub action: ActionKind,
    pub reason: String,
    pub evidence: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorktreeFinding {
    pub repo_path: PathBuf,
    pub worktree_path: PathBuf,
    pub branch: String,
    pub prunable: bool,
    pub dirty_files: usize,
    pub ahead_commits: Option<usize>,
    pub physical_bytes: u64,
    pub tier: SafetyTier,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditReport {
    pub schema_version: u32,
    pub generated_at: DateTime<Utc>,
    pub home_dir: PathBuf,
    pub total_protected_bytes: u64,
    pub total_safe_bytes: u64,
    pub total_review_bytes: u64,
    pub findings: Vec<Finding>,
    pub worktrees: Vec<WorktreeFinding>,
}

/// Three-tier session media compaction strategy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CompactMode {
    /// Smart tiered default:
    /// - User-pasted images: untouched (100% original pixels when `preserve_user_images` is true)
    /// - `compacted` duplicate checkpoints: valid 1x1 PNG placeholder
    /// - Agent tool screenshots & imageGeneration: readable thumbnails (JPEG / Indexed PNG)
    Smart,
    /// Aggressive strip of machine-generated media:
    /// - User-pasted images: untouched (when `preserve_user_images` is true)
    /// - `compacted` checkpoints + ALL agent tool/generated images: valid 1x1 PNG placeholder
    StripAgent,
    /// Reversible content-addressed cold archive:
    /// - Same in-place footprint as `Smart` (readable thumbnails in UI, 1x1 in `compacted`, user images untouched)
    /// - Deduplicates & stores exact original image payloads (zstd-compressed by SHA-256) in `archive_dir`
    ///   so `agentdiet unarchive` can restore 100% exact original pixels anytime.
    Archive,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompactOptions {
    pub mode: CompactMode,
    pub max_dim: u32,
    pub jpeg_quality: u8,
    pub dry_run: bool,
    pub include_sqlite: bool,
    pub backup_dir: Option<PathBuf>,
    pub archive_dir: Option<PathBuf>,
    pub min_file_bytes: u64,
    pub allow_while_running: bool,
    /// Keep user-pasted images (`user input_image` / `userMessage`) 100% untouched. Default: true.
    pub preserve_user_images: bool,
    /// Only compact threads whose newest segment is at least `N` days old (protects active work).
    pub older_than_days: Option<u64>,
}

impl Default for CompactOptions {
    fn default() -> Self {
        Self {
            mode: CompactMode::Smart,
            max_dim: 768,
            jpeg_quality: 68,
            dry_run: true,
            include_sqlite: false,
            backup_dir: None,
            archive_dir: None,
            min_file_bytes: 512 * 1024, // 512 KB
            allow_while_running: false,
            preserve_user_images: true,
            older_than_days: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileCompactOutcome {
    pub path: PathBuf,
    pub original_bytes: u64,
    pub compacted_bytes: u64,
    pub images_total: usize,
    pub images_unique: usize,
    pub raw_b64_images: usize,
    pub user_images_preserved: usize,
    pub compacted_images_stripped: usize,
    pub agent_images_compacted: usize,
    pub lineage_remapped: Option<String>,
    pub text_hash_verified: bool,
    pub modified: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompactReport {
    pub provider: String,
    pub mode: CompactMode,
    pub dry_run: bool,
    pub preserve_user_images: bool,
    pub older_than_days: Option<u64>,
    pub files_scanned: usize,
    pub files_skipped_recent: usize,
    pub files_modified: usize,
    pub original_bytes: u64,
    pub compacted_bytes: u64,
    pub bytes_saved: u64,
    pub user_images_preserved: usize,
    pub compacted_images_stripped: usize,
    pub agent_images_compacted: usize,
    pub sqlite_before_bytes: Option<u64>,
    pub sqlite_after_bytes: Option<u64>,
    pub sqlite_rows_compacted: usize,
    pub sqlite_projection_updated: usize,
    pub backup_manifest: Option<PathBuf>,
    pub archive_manifest: Option<PathBuf>,
    pub archive_unique_blobs: usize,
    pub archive_blob_bytes: u64,
    pub outcomes: Vec<FileCompactOutcome>,
}

/// NDJSON event contract for CLI streaming and future SwiftUI MenuBar helper integration (zero FFI).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum StreamEvent {
    AuditStarted {
        home_dir: PathBuf,
    },
    FindingDiscovered {
        finding: Finding,
    },
    WorktreeDiscovered {
        worktree: WorktreeFinding,
    },
    AuditComplete {
        report: AuditReport,
    },
    CompactProgress {
        provider: String,
        current: usize,
        total: usize,
        file_name: String,
        bytes_saved_so_far: u64,
    },
    CompactFileProcessed {
        outcome: FileCompactOutcome,
    },
    CompactComplete {
        report: CompactReport,
    },
}

pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.1} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}
