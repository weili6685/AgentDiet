use agentdiet_core::antigravity::compact_antigravity_with_progress;
use agentdiet_core::claude::compact_claude_with_progress;
use agentdiet_core::codex::{compact_codex_with_progress, unarchive_codex};
use agentdiet_core::cursor::{
    SPEC_KIRO, SPEC_TRAE, SPEC_WINDSURF, compact_cursor, compact_vscode_state_db,
};
use agentdiet_core::custom::{CustomProviderSpec, CustomProvidersConfig, custom_config_path};
use agentdiet_core::guard::{purge_manifest_backup, restore_from_manifest, safe_trash_path};
use agentdiet_core::protocol::{
    ActionKind, AuditReport, CompactMode, CompactOptions, CompactReport, SafetyTier, StreamEvent,
    format_bytes,
};
use agentdiet_core::run_audit;
use agentdiet_core::scanner::dir_physical_bytes;
use anyhow::{Context, Result};
use clap::{Parser, Subcommand, ValueEnum};
use serde_json::{Value, json};
use std::fs;
use std::path::PathBuf;

#[derive(Parser, Debug)]
#[command(
    name = "agentdiet",
    version,
    about = "Session-Sacred AI Coding Agent storage auditor & lossless session compactor (CLI + MCP)"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand, Debug)]
enum Commands {
    /// Read-only audit across Codex, Claude Code, Antigravity, Cursor, WorkBuddy, OpenClaw, Qoder, Windsurf, Trae, Kiro, Cline/Roo, OpenCode, Cherry Studio, custom providers, AI caches, and git worktrees.
    Audit {
        /// Override home directory (defaults to $HOME).
        #[arg(long)]
        home: Option<PathBuf>,
        /// Additional directories to scan for linked git worktrees (repeatable).
        #[arg(long = "worktree-root")]
        worktree_roots: Vec<PathBuf>,
        /// Output format: table, json, or jsonl (NDJSON stream contract for GUI helpers).
        #[arg(long, value_enum, default_value_t = OutputFormat::Table)]
        format: OutputFormat,
    },

    /// Losslessly compact bloated embedded media inside AI Agent sessions (text is 100% preserved).
    Compact {
        #[command(subcommand)]
        target: CompactTarget,
    },

    /// Move ONLY `safe` tier cache findings to the OS Trash (mechanically blocks Session-Sacred paths).
    CleanSafe {
        /// Override home directory (defaults to $HOME).
        #[arg(long)]
        home: Option<PathBuf>,
        /// Restrict cleanup to specific finding IDs (repeatable).
        #[arg(long = "id")]
        ids: Vec<String>,
        /// Skip `lsof` open-file check before trashing.
        #[arg(long)]
        skip_lsof: bool,
        /// Actually move eligible Safe items to OS Trash (default is dry-run).
        #[arg(long)]
        apply: bool,
        /// Output format: table or json.
        #[arg(long, value_enum, default_value_t = CleanFormat::Table)]
        format: CleanFormat,
    },

    /// Restore from either a `restore_manifest.json` (backup) or `archive_manifest.json` (cold blob store) with SHA-256 verification.
    Restore {
        /// Path to `restore_manifest.json` or `archive_manifest.json`.
        manifest: PathBuf,
    },

    /// Restore 100% original pixels and lineage offsets from an `--mode archive` `archive_manifest.json`.
    Unarchive {
        /// Path to `archive_manifest.json`.
        manifest: PathBuf,
    },

    /// Move a verified AgentDiet backup/archive folder to OS Trash to actually reclaim disk space.
    PurgeBackup {
        /// Path to `restore_manifest.json` or `archive_manifest.json`.
        manifest: PathBuf,
        /// Actually move the backup directory to OS Trash (default is DRY-RUN).
        #[arg(long)]
        apply: bool,
        /// Output format: table or json.
        #[arg(long, value_enum, default_value_t = CleanFormat::Table)]
        format: CleanFormat,
    },

    /// Create a starter `~/.config/agentdiet/providers.json` template (if missing) and print its path.
    InitConfig {
        /// Override home directory (defaults to $HOME).
        #[arg(long)]
        home: Option<PathBuf>,
    },

    /// Run the read-only / dry-run MCP server over stdio (JSON-RPC 2.0).
    Mcp,
}

#[derive(Subcommand, Debug)]
enum CompactTarget {
    /// Losslessly compact Codex rollout files (.jsonl / .jsonl.zst) and optional thread_history_1.sqlite.
    Codex {
        /// Path to Codex home directory (defaults to ~/.codex).
        #[arg(long)]
        codex_home: Option<PathBuf>,
        /// 3-tier policy: `smart` (default: keep user images, 1x1 strip compacted dupes, thumbnail agent media),
        /// `strip-agent` (keep user images, 1x1 strip all machine screenshots),
        /// or `archive` (readable thumbnails in-place + deduplicated reversible SHA-256 cold blob archive).
        #[arg(long, value_enum, default_value_t = CliCompactMode::Smart)]
        mode: CliCompactMode,
        /// Max width/height in pixels for thumbnail mode (`smart` / `archive`).
        #[arg(long, default_value_t = 768)]
        max_dim: u32,
        /// JPEG quality (30-95) for inline data:image/* screenshots (`smart` / `archive`).
        #[arg(long, default_value_t = 68)]
        quality: u8,
        /// Skip rollout files smaller than this size in MB unless needed for paginated lineage remapping.
        #[arg(long, default_value_t = 1.0)]
        min_mb: f64,
        /// Also compact user-pasted screenshots instead of keeping them 100% original pixels (by default user images are preserved).
        #[arg(long)]
        no_preserve_user_images: bool,
        /// Only compact threads whose newest segment is at least N days old (skips active lineages cleanly).
        #[arg(long)]
        older_than_days: Option<u64>,
        /// Also compact `imageGeneration` blobs in `thread_history_1.sqlite`, sync projection & turn byte offsets, and VACUUM.
        #[arg(long)]
        include_sqlite: bool,
        /// Custom backup directory for `smart`/`strip-agent` modes (defaults to `<codex_home>/.agentdiet-backups/<timestamp>`).
        #[arg(long)]
        backup_dir: Option<PathBuf>,
        /// Custom cold blob archive directory for `archive` mode (can point to an external SSD/NAS; defaults to `<codex_home>/.agentdiet-archive/<timestamp>`).
        #[arg(long)]
        archive_dir: Option<PathBuf>,
        /// Bypass running-Codex guard (only use on isolated copies or if you know active threads are idle).
        #[arg(long)]
        allow_while_running: bool,
        /// Actually write compacted files (default is DRY-RUN).
        #[arg(long)]
        apply: bool,
        /// Output format: table, json, or jsonl.
        #[arg(long, value_enum, default_value_t = OutputFormat::Table)]
        format: OutputFormat,
    },

    /// Losslessly compact Claude Code session JSONL files (`~/.claude/projects/**/*.jsonl`).
    Claude {
        /// Path to Claude home directory (defaults to ~/.claude).
        #[arg(long)]
        claude_home: Option<PathBuf>,
        /// 3-tier policy: `smart` (default: keep user-pasted images, 1x1 strip progress dupes, thumbnail tool_result screenshots),
        /// `strip-agent` (keep user images, 1x1 strip all tool_result/progress screenshots),
        /// or `archive` (readable thumbnails in-place + deduplicated reversible SHA-256 cold blob archive).
        #[arg(long, value_enum, default_value_t = CliCompactMode::Smart)]
        mode: CliCompactMode,
        /// Max width/height in pixels for thumbnail mode (`smart` / `archive`).
        #[arg(long, default_value_t = 768)]
        max_dim: u32,
        /// JPEG quality (30-95) for transcoded screenshots (`smart` / `archive`).
        #[arg(long, default_value_t = 68)]
        quality: u8,
        /// Skip JSONL files smaller than this size in MB (default 0.5 MB).
        #[arg(long, default_value_t = 0.5)]
        min_mb: f64,
        /// Also compact user-pasted screenshots instead of keeping them 100% original pixels.
        #[arg(long)]
        no_preserve_user_images: bool,
        /// Only compact session families whose newest file is at least N days old.
        #[arg(long)]
        older_than_days: Option<u64>,
        /// Custom backup directory for `smart`/`strip-agent` modes (defaults to `<claude_home>/.agentdiet-backups/<timestamp>`).
        #[arg(long)]
        backup_dir: Option<PathBuf>,
        /// Custom cold blob archive directory for `archive` mode (can point to an external SSD/NAS).
        #[arg(long)]
        archive_dir: Option<PathBuf>,
        /// Bypass running-Claude guard (only use on isolated copies or idle sessions).
        #[arg(long)]
        allow_while_running: bool,
        /// Actually write compacted files (default is DRY-RUN).
        #[arg(long)]
        apply: bool,
        /// Output format: table, json, or jsonl.
        #[arg(long, value_enum, default_value_t = OutputFormat::Table)]
        format: OutputFormat,
    },

    /// Losslessly compact Cursor IDE storage (`state.vscdb` WAL checkpoint + VACUUM + stale `state.vscdb.backup` cleanup).
    Cursor {
        /// Path to Cursor Application Support dir or $HOME (defaults to $HOME).
        #[arg(long)]
        cursor_dir: Option<PathBuf>,
        /// Custom backup directory for `state.vscdb` (defaults to `<globalStorage>/.agentdiet-backups/<timestamp>`).
        #[arg(long)]
        backup_dir: Option<PathBuf>,
        /// Bypass running-Cursor guard (only use on isolated copies).
        #[arg(long)]
        allow_while_running: bool,
        /// Actually run VACUUM and trash stale `state.vscdb.backup` (default is DRY-RUN).
        #[arg(long)]
        apply: bool,
        /// Output format: table, json, or jsonl.
        #[arg(long, value_enum, default_value_t = OutputFormat::Table)]
        format: OutputFormat,
    },

    /// Losslessly compact Antigravity brain screenshots (.png/.jpg) and optional `state.vscdb` VACUUM (never touches conversations/transcripts).
    Antigravity {
        /// Path to Antigravity root (`~/.gemini/antigravity`) or `$HOME` (defaults to `$HOME`).
        #[arg(long)]
        antigravity_dir: Option<PathBuf>,
        /// 3-tier policy: `smart` (default: quantize/resize auto-agent screenshots, keep user artifacts untouched),
        /// `strip-agent` (1x1 strip auto-agent PNGs, keep user artifacts untouched),
        /// or `archive` (quantize in-place + write full-pixel backup into `--archive-dir` / external SSD).
        #[arg(long, value_enum, default_value_t = CliCompactMode::Smart)]
        mode: CliCompactMode,
        /// Max width/height in pixels for resized screenshots (default 1024).
        #[arg(long, default_value_t = 1024)]
        max_dim: u32,
        /// JPEG quality (30-95) for JPEG screenshots (default 72).
        #[arg(long, default_value_t = 72)]
        quality: u8,
        /// Skip image files smaller than this size in KB (default 150 KB).
        #[arg(long, default_value_t = 150)]
        min_kb: u64,
        /// Also compact non-auto artifact images instead of keeping them 100% original pixels.
        #[arg(long)]
        no_preserve_user_images: bool,
        /// Only compact media files older than N days (skips active conversations cleanly).
        #[arg(long)]
        older_than_days: Option<u64>,
        /// Also run SQLite WAL checkpoint + VACUUM on `~/Library/Application Support/Antigravity/User/globalStorage/state.vscdb`.
        #[arg(long)]
        include_sqlite: bool,
        /// Custom backup directory (defaults to `~/.gemini/antigravity/.agentdiet-backups/<timestamp>`).
        #[arg(long)]
        backup_dir: Option<PathBuf>,
        /// Custom archive directory for `archive` mode (can point to an external SSD/NAS).
        #[arg(long)]
        archive_dir: Option<PathBuf>,
        /// Bypass running-Antigravity guard when `--include-sqlite` is set or files are open.
        #[arg(long)]
        allow_while_running: bool,
        /// Actually write compacted files (default is DRY-RUN).
        #[arg(long)]
        apply: bool,
        /// Output format: table, json, or jsonl.
        #[arg(long, value_enum, default_value_t = OutputFormat::Table)]
        format: OutputFormat,
    },

    /// Losslessly compact Windsurf IDE `state.vscdb` (WAL checkpoint + VACUUM + SHA-256 backup).
    Windsurf {
        /// Path to Windsurf Application Support dir or $HOME (defaults to $HOME).
        #[arg(long)]
        windsurf_dir: Option<PathBuf>,
        /// Custom backup directory for `state.vscdb`.
        #[arg(long)]
        backup_dir: Option<PathBuf>,
        /// Bypass running-Windsurf guard.
        #[arg(long)]
        allow_while_running: bool,
        /// Actually run VACUUM (default is DRY-RUN).
        #[arg(long)]
        apply: bool,
        /// Output format: table, json, or jsonl.
        #[arg(long, value_enum, default_value_t = OutputFormat::Table)]
        format: OutputFormat,
    },

    /// Losslessly compact Trae IDE `state.vscdb` (WAL checkpoint + VACUUM + SHA-256 backup).
    Trae {
        /// Path to Trae Application Support dir or $HOME (defaults to $HOME).
        #[arg(long)]
        trae_dir: Option<PathBuf>,
        /// Custom backup directory for `state.vscdb`.
        #[arg(long)]
        backup_dir: Option<PathBuf>,
        /// Bypass running-Trae guard.
        #[arg(long)]
        allow_while_running: bool,
        /// Actually run VACUUM (default is DRY-RUN).
        #[arg(long)]
        apply: bool,
        /// Output format: table, json, or jsonl.
        #[arg(long, value_enum, default_value_t = OutputFormat::Table)]
        format: OutputFormat,
    },

    /// Losslessly compact Kiro IDE `state.vscdb` (WAL checkpoint + VACUUM + SHA-256 backup).
    Kiro {
        /// Path to Kiro Application Support dir or $HOME (defaults to $HOME).
        #[arg(long)]
        kiro_dir: Option<PathBuf>,
        /// Custom backup directory for `state.vscdb`.
        #[arg(long)]
        backup_dir: Option<PathBuf>,
        /// Bypass running-Kiro guard.
        #[arg(long)]
        allow_while_running: bool,
        /// Actually run VACUUM (default is DRY-RUN).
        #[arg(long)]
        apply: bool,
        /// Output format: table, json, or jsonl.
        #[arg(long, value_enum, default_value_t = OutputFormat::Table)]
        format: OutputFormat,
    },
}

#[derive(ValueEnum, Clone, Copy, Debug, PartialEq, Eq)]
enum OutputFormat {
    Table,
    Json,
    Jsonl,
}

#[derive(ValueEnum, Clone, Copy, Debug, PartialEq, Eq)]
enum CleanFormat {
    Table,
    Json,
}

#[derive(ValueEnum, Clone, Copy, Debug, PartialEq, Eq)]
enum CliCompactMode {
    Smart,
    StripAgent,
    Archive,
}

fn default_home() -> Result<PathBuf> {
    std::env::var("HOME")
        .map(PathBuf::from)
        .context("Could not resolve $HOME environment variable")
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    match cli.command {
        Commands::Audit {
            home,
            worktree_roots,
            format,
        } => {
            let home_dir = match home {
                Some(h) => h,
                None => default_home()?,
            };
            if format == OutputFormat::Jsonl {
                emit_jsonl(&StreamEvent::AuditStarted {
                    home_dir: home_dir.clone(),
                })?;
            }
            let report = run_audit(&home_dir, &worktree_roots);
            match format {
                OutputFormat::Json => {
                    println!("{}", serde_json::to_string_pretty(&report)?);
                }
                OutputFormat::Jsonl => {
                    for f in &report.findings {
                        emit_jsonl(&StreamEvent::FindingDiscovered { finding: f.clone() })?;
                    }
                    for w in &report.worktrees {
                        emit_jsonl(&StreamEvent::WorktreeDiscovered {
                            worktree: w.clone(),
                        })?;
                    }
                    emit_jsonl(&StreamEvent::AuditComplete { report })?;
                }
                OutputFormat::Table => print_audit_table(&report),
            }
        }

        Commands::Compact { target } => match target {
            CompactTarget::Codex {
                codex_home,
                mode,
                max_dim,
                quality,
                min_mb,
                no_preserve_user_images,
                older_than_days,
                include_sqlite,
                backup_dir,
                archive_dir,
                allow_while_running,
                apply,
                format,
            } => {
                let codex_dir = match codex_home {
                    Some(p) => p,
                    None => default_home()?.join(".codex"),
                };
                let opts = CompactOptions {
                    mode: match mode {
                        CliCompactMode::Smart => CompactMode::Smart,
                        CliCompactMode::StripAgent => CompactMode::StripAgent,
                        CliCompactMode::Archive => CompactMode::Archive,
                    },
                    max_dim: max_dim.clamp(128, 4096),
                    jpeg_quality: quality.clamp(30, 95),
                    dry_run: !apply,
                    include_sqlite,
                    backup_dir,
                    archive_dir,
                    min_file_bytes: (min_mb.max(0.0) * 1024.0 * 1024.0) as u64,
                    allow_while_running,
                    preserve_user_images: !no_preserve_user_images,
                    older_than_days,
                };

                let progress_cb = |current: usize, total: usize, path: &std::path::Path, saved: u64| {
                    if format == OutputFormat::Jsonl && (current == 1 || current == total || current % 5 == 0) {
                        let fname = path
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_default();
                        let _ = emit_jsonl(&StreamEvent::CompactProgress {
                            provider: "codex".into(),
                            current,
                            total,
                            file_name: fname,
                            bytes_saved_so_far: saved,
                        });
                    }
                };
                let report = compact_codex_with_progress(&codex_dir, &opts, Some(&progress_cb))?;
                emit_compact_report(report, format)?;
            }
            CompactTarget::Claude {
                claude_home,
                mode,
                max_dim,
                quality,
                min_mb,
                no_preserve_user_images,
                older_than_days,
                backup_dir,
                archive_dir,
                allow_while_running,
                apply,
                format,
            } => {
                let claude_dir = match claude_home {
                    Some(p) => p,
                    None => default_home()?.join(".claude"),
                };
                let opts = CompactOptions {
                    mode: match mode {
                        CliCompactMode::Smart => CompactMode::Smart,
                        CliCompactMode::StripAgent => CompactMode::StripAgent,
                        CliCompactMode::Archive => CompactMode::Archive,
                    },
                    max_dim: max_dim.clamp(128, 4096),
                    jpeg_quality: quality.clamp(30, 95),
                    dry_run: !apply,
                    include_sqlite: false,
                    backup_dir,
                    archive_dir,
                    min_file_bytes: (min_mb.max(0.0) * 1024.0 * 1024.0) as u64,
                    allow_while_running,
                    preserve_user_images: !no_preserve_user_images,
                    older_than_days,
                };

                let progress_cb = |current: usize, total: usize, path: &std::path::Path, saved: u64| {
                    if format == OutputFormat::Jsonl && (current == 1 || current == total || current % 3 == 0) {
                        let fname = path
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_default();
                        let _ = emit_jsonl(&StreamEvent::CompactProgress {
                            provider: "claude".into(),
                            current,
                            total,
                            file_name: fname,
                            bytes_saved_so_far: saved,
                        });
                    }
                };
                let report = compact_claude_with_progress(&claude_dir, &opts, Some(&progress_cb))?;
                emit_compact_report(report, format)?;
            }
            CompactTarget::Cursor {
                cursor_dir,
                backup_dir,
                allow_while_running,
                apply,
                format,
            } => {
                let target_dir = match cursor_dir {
                    Some(p) => p,
                    None => default_home()?,
                };
                let opts = CompactOptions {
                    dry_run: !apply,
                    backup_dir,
                    allow_while_running,
                    ..Default::default()
                };
                let report = compact_cursor(&target_dir, &opts)?;
                emit_compact_report(report, format)?;
            }
            CompactTarget::Antigravity {
                antigravity_dir,
                mode,
                max_dim,
                quality,
                min_kb,
                no_preserve_user_images,
                older_than_days,
                include_sqlite,
                backup_dir,
                archive_dir,
                allow_while_running,
                apply,
                format,
            } => {
                let target_dir = match antigravity_dir {
                    Some(p) => p,
                    None => default_home()?,
                };
                let opts = CompactOptions {
                    mode: match mode {
                        CliCompactMode::Smart => CompactMode::Smart,
                        CliCompactMode::StripAgent => CompactMode::StripAgent,
                        CliCompactMode::Archive => CompactMode::Archive,
                    },
                    max_dim: max_dim.clamp(128, 4096),
                    jpeg_quality: quality.clamp(30, 95),
                    dry_run: !apply,
                    include_sqlite,
                    backup_dir,
                    archive_dir,
                    min_file_bytes: min_kb.saturating_mul(1024),
                    allow_while_running,
                    preserve_user_images: !no_preserve_user_images,
                    older_than_days,
                };
                let progress_cb = |current: usize, total: usize, path: &std::path::Path, saved: u64| {
                    if format == OutputFormat::Jsonl && (current == 1 || current == total || current % 20 == 0) {
                        let fname = path
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_default();
                        let _ = emit_jsonl(&StreamEvent::CompactProgress {
                            provider: "antigravity".into(),
                            current,
                            total,
                            file_name: fname,
                            bytes_saved_so_far: saved,
                        });
                    }
                };
                let report =
                    compact_antigravity_with_progress(&target_dir, &opts, Some(&progress_cb))?;
                emit_compact_report(report, format)?;
            }
            CompactTarget::Windsurf {
                windsurf_dir,
                backup_dir,
                allow_while_running,
                apply,
                format,
            } => {
                let target_dir = match windsurf_dir {
                    Some(p) => p,
                    None => default_home()?,
                };
                let opts = CompactOptions {
                    dry_run: !apply,
                    backup_dir,
                    allow_while_running,
                    ..Default::default()
                };
                let report = compact_vscode_state_db(SPEC_WINDSURF, &target_dir, &opts)?;
                emit_compact_report(report, format)?;
            }
            CompactTarget::Trae {
                trae_dir,
                backup_dir,
                allow_while_running,
                apply,
                format,
            } => {
                let target_dir = match trae_dir {
                    Some(p) => p,
                    None => default_home()?,
                };
                let opts = CompactOptions {
                    dry_run: !apply,
                    backup_dir,
                    allow_while_running,
                    ..Default::default()
                };
                let report = compact_vscode_state_db(SPEC_TRAE, &target_dir, &opts)?;
                emit_compact_report(report, format)?;
            }
            CompactTarget::Kiro {
                kiro_dir,
                backup_dir,
                allow_while_running,
                apply,
                format,
            } => {
                let target_dir = match kiro_dir {
                    Some(p) => p,
                    None => default_home()?,
                };
                let opts = CompactOptions {
                    dry_run: !apply,
                    backup_dir,
                    allow_while_running,
                    ..Default::default()
                };
                let report = compact_vscode_state_db(SPEC_KIRO, &target_dir, &opts)?;
                emit_compact_report(report, format)?;
            }
        },

        Commands::CleanSafe {
            home,
            ids,
            skip_lsof,
            apply,
            format,
        } => {
            let home_dir = match home {
                Some(h) => h,
                None => default_home()?,
            };
            let report = run_audit(&home_dir, &[]);
            let candidates: Vec<_> = report
                .findings
                .into_iter()
                .filter(|f| f.tier == SafetyTier::Safe && f.action == ActionKind::TrashPath)
                .filter(|f| ids.is_empty() || ids.iter().any(|wanted| wanted == &f.id))
                .collect();

            let mut results = Vec::new();
            let mut reclaimed = 0u64;

            for item in &candidates {
                if !apply {
                    results.push(json!({
                        "id": item.id,
                        "path": item.path,
                        "bytes": item.physical_bytes,
                        "status": "dry_run_eligible"
                    }));
                    reclaimed += item.physical_bytes;
                } else {
                    match safe_trash_path(&item.path, !skip_lsof) {
                        Ok(()) => {
                            reclaimed += item.physical_bytes;
                            results.push(json!({
                                "id": item.id,
                                "path": item.path,
                                "bytes": item.physical_bytes,
                                "status": "moved_to_trash"
                            }));
                        }
                        Err(e) => {
                            results.push(json!({
                                "id": item.id,
                                "path": item.path,
                                "bytes": item.physical_bytes,
                                "status": "skipped",
                                "error": e.to_string()
                            }));
                        }
                    }
                }
            }

            match format {
                CleanFormat::Json => {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&json!({
                            "dry_run": !apply,
                            "total_bytes": reclaimed,
                            "total_human": format_bytes(reclaimed),
                            "items": results
                        }))?
                    );
                }
                CleanFormat::Table => {
                    let banner = if apply { "APPLIED" } else { "DRY-RUN" };
                    println!("agentdiet clean-safe [{banner}]");
                    if candidates.is_empty() {
                        println!("  No Safe trashable cache findings matched.");
                    } else {
                        for r in &results {
                            println!(
                                "  [{:<16}] {:>10}  {} ({})",
                                r["status"].as_str().unwrap_or(""),
                                format_bytes(r["bytes"].as_u64().unwrap_or(0)),
                                r["id"].as_str().unwrap_or(""),
                                r["path"].as_str().unwrap_or(""),
                            );
                            if let Some(err) = r.get("error").and_then(|e| e.as_str()) {
                                println!("      ! {err}");
                            }
                        }
                        println!(
                            "\nTotal {}: {}",
                            if apply { "moved to Trash" } else { "eligible" },
                            format_bytes(reclaimed)
                        );
                        if !apply {
                            println!("Run again with `--apply` to move these Safe items to Trash.");
                        }
                    }
                }
            }
        }

        Commands::Restore { manifest } => {
            let raw = fs::read_to_string(&manifest)
                .with_context(|| format!("read manifest {}", manifest.display()))?;
            let parsed: Value = serde_json::from_str(&raw)?;
            if parsed.get("archive_dir").is_some() {
                let count = unarchive_codex(&manifest)?;
                println!(
                    "Unarchived {count} file(s) with 100% original pixels & SHA-256 verification from {}",
                    manifest.display()
                );
            } else {
                let count = restore_from_manifest(&manifest)?;
                println!(
                    "Restored {count} file(s) with SHA-256 verification from {}",
                    manifest.display()
                );
            }
        }

        Commands::Unarchive { manifest } => {
            let count = unarchive_codex(&manifest)?;
            println!(
                "Unarchived {count} file(s) with 100% original pixels & SHA-256 verification from {}",
                manifest.display()
            );
        }

        Commands::PurgeBackup {
            manifest,
            apply,
            format,
        } => {
            let backup_dir = manifest
                .parent()
                .context("manifest path has no parent directory")?;
            let reclaimed = if apply {
                purge_manifest_backup(&manifest)?
            } else {
                dir_physical_bytes(backup_dir)
            };
            match format {
                CleanFormat::Json => {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&json!({
                            "dry_run": !apply,
                            "manifest": manifest,
                            "backup_dir": backup_dir,
                            "reclaimed_bytes": reclaimed,
                            "reclaimed_human": format_bytes(reclaimed),
                        }))?
                    );
                }
                CleanFormat::Table => {
                    let banner = if apply { "PURGED TO TRASH" } else { "DRY-RUN" };
                    println!("agentdiet purge-backup [{banner}]");
                    println!("  Backup dir: {}", backup_dir.display());
                    println!("  Space {}: {}", if apply { "reclaimed" } else { "reclaimable" }, format_bytes(reclaimed));
                    if !apply {
                        println!("  Re-run with `--apply` once you have verified your chats in the target app.");
                    }
                }
            }
        }

        Commands::InitConfig { home } => {
            let home_dir = match home {
                Some(h) => h,
                None => default_home()?,
            };
            let cfg_path = custom_config_path(&home_dir);
            if !cfg_path.exists() {
                if let Some(parent) = cfg_path.parent() {
                    fs::create_dir_all(parent)?;
                }
                let template = CustomProvidersConfig {
                    providers: vec![CustomProviderSpec {
                        id: "example-agent".into(),
                        name: "Example Custom Agent".into(),
                        protected_paths: vec!["~/.example-agent/sessions".into()],
                        safe_cache_paths: vec!["~/.example-agent/logs".into()],
                        review_paths: vec!["~/.example-agent/models".into()],
                    }],
                };
                fs::write(&cfg_path, serde_json::to_vec_pretty(&template)?)?;
            }
            println!("{}", cfg_path.display());
        }

        Commands::Mcp => {
            agentdiet_mcp::run_stdio_server()?;
        }
    }
    Ok(())
}

fn emit_jsonl(event: &StreamEvent) -> Result<()> {
    use std::io::Write;
    let mut out = std::io::stdout().lock();
    let line = serde_json::to_string(event)?;
    match writeln!(out, "{line}") {
        Ok(()) => {
            let _ = out.flush();
            Ok(())
        }
        Err(e) if e.kind() == std::io::ErrorKind::BrokenPipe => Ok(()),
        Err(e) => Err(e.into()),
    }
}

fn emit_compact_report(report: CompactReport, format: OutputFormat) -> Result<()> {
    match format {
        OutputFormat::Json => {
            println!("{}", serde_json::to_string_pretty(&report)?);
        }
        OutputFormat::Jsonl => {
            for o in &report.outcomes {
                emit_jsonl(&StreamEvent::CompactFileProcessed { outcome: o.clone() })?;
            }
            emit_jsonl(&StreamEvent::CompactComplete { report })?;
        }
        OutputFormat::Table => print_compact_table(&report),
    }
    Ok(())
}

fn print_audit_table(report: &AuditReport) {
    println!("agentdiet audit — {}", report.home_dir.display());
    println!(
        "  PROTECTED (Session-Sacred): {:>10}   SAFE (Trashable): {:>10}   REVIEW: {:>10}",
        format_bytes(report.total_protected_bytes),
        format_bytes(report.total_safe_bytes),
        format_bytes(report.total_review_bytes),
    );
    println!();

    for (tier, title) in [
        (SafetyTier::Protected, "PROTECTED (Session-Sacred — NEVER Deleted)"),
        (SafetyTier::Safe, "SAFE (Caches / Updaters — Trashable)"),
        (SafetyTier::Review, "REVIEW (Needs Human Confirmation)"),
    ] {
        let items: Vec<_> = report.findings.iter().filter(|f| f.tier == tier).collect();
        if items.is_empty() {
            continue;
        }
        println!("== {title} ==");
        for f in items {
            println!(
                "  {:>10}  {:<28}  {}",
                format_bytes(f.physical_bytes),
                f.id,
                f.label
            );
            println!("              path:   {}", f.path.display());
            println!("              action: {:?} — {}", f.action, f.reason);
            if !f.evidence.is_empty() {
                println!("              info:   {}", f.evidence.join(" | "));
            }
        }
        println!();
    }

    if !report.worktrees.is_empty() {
        println!("== GIT WORKTREES ({}) ==", report.worktrees.len());
        for w in &report.worktrees {
            let tier_tag = match w.tier {
                SafetyTier::Safe => "SAFE  ",
                SafetyTier::Review => "REVIEW",
                SafetyTier::Protected => "PROT  ",
            };
            println!(
                "  [{tier_tag}] {:>10}  {} (branch: {})",
                format_bytes(w.physical_bytes),
                w.worktree_path.display(),
                w.branch
            );
            println!("           {}", w.reason);
        }
        println!();
    }
}

fn print_compact_table(report: &CompactReport) {
    let banner = if report.dry_run { "DRY-RUN" } else { "APPLIED" };
    let pct = if report.original_bytes > 0 {
        (report.bytes_saved as f64 / report.original_bytes as f64) * 100.0
    } else {
        0.0
    };
    println!(
        "agentdiet compact {} [{banner}] (mode={:?}, preserve_user_images={}{})",
        report.provider,
        report.mode,
        report.preserve_user_images,
        report
            .older_than_days
            .map(|d| format!(", older_than_days={d}"))
            .unwrap_or_default()
    );
    let unit_label = match report.provider.as_str() {
        "codex" => "Rollouts",
        "claude" => "Sessions",
        "antigravity" => "Media files",
        "cursor" | "windsurf" | "trae" | "kiro" => "DB files",
        _ => "Files",
    };
    println!(
        "  {unit_label} scanned: {}  |  eligible/modified: {}  |  skipped recent: {}",
        report.files_scanned, report.files_modified, report.files_skipped_recent
    );
    println!(
        "  {unit_label}: {} -> {}  (saved {}, -{pct:.1}%)",
        format_bytes(report.original_bytes),
        format_bytes(report.compacted_bytes),
        format_bytes(report.bytes_saved),
    );
    println!(
        "  Media breakdown: user preserved={}  |  compacted 1x1 stripped={}  |  agent media compacted={}",
        report.user_images_preserved,
        report.compacted_images_stripped,
        report.agent_images_compacted,
    );
    if report.mode == CompactMode::Archive {
        println!(
            "  Archive store:   {} unique deduped blobs ({})",
            report.archive_unique_blobs,
            format_bytes(report.archive_blob_bytes),
        );
    }
    if let (Some(b), Some(a)) = (report.sqlite_before_bytes, report.sqlite_after_bytes) {
        println!(
            "  SQLite:   {} -> {}  (candidate/compacted rows: {}, projections synced: {})",
            format_bytes(b),
            format_bytes(a),
            report.sqlite_rows_compacted,
            report.sqlite_projection_updated,
        );
    }
    if let Some(ref m) = report.backup_manifest {
        println!("  Backup manifest:  {}", m.display());
        println!("  Undo anytime:     agentdiet restore {:?}", m);
        println!("  Reclaim backup:   agentdiet purge-backup {:?} --apply  (run AFTER verifying chats!)", m);
    }
    if let Some(ref m) = report.archive_manifest {
        println!("  Archive manifest: {}", m.display());
        println!("  Restore pixels:   agentdiet unarchive {:?}", m);
    }

    let mut top: Vec<_> = report.outcomes.iter().filter(|o| o.modified).collect();
    top.sort_by(|a, b| {
        b.original_bytes
            .saturating_sub(b.compacted_bytes)
            .cmp(&a.original_bytes.saturating_sub(a.compacted_bytes))
    });
    if !top.is_empty() {
        println!("\nTop compacted files:");
        for o in top.iter().take(15) {
            let saved = o.original_bytes.saturating_sub(o.compacted_bytes);
            let name = o
                .path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| o.path.display().to_string());
            let lineage = o
                .lineage_remapped
                .as_ref()
                .map(|s| format!(" [lineage {s}]"))
                .unwrap_or_default();
            println!(
                "  {:>9} -> {:>9} (-{:>9}) | user_kept={} cmp_strip={} agt={} | {}{}",
                format_bytes(o.original_bytes),
                format_bytes(o.compacted_bytes),
                format_bytes(saved),
                o.user_images_preserved,
                o.compacted_images_stripped,
                o.agent_images_compacted,
                name,
                lineage,
            );
        }
    }

    if report.dry_run {
        let app_name = match report.provider.as_str() {
            "claude" => "Claude Code",
            "cursor" => "Cursor",
            "antigravity" => "Antigravity",
            "windsurf" => "Windsurf",
            "trae" => "Trae",
            "kiro" => "Kiro",
            _ => "Codex",
        };
        println!(
            "\nDry-run only — zero files modified. Quit {app_name} and re-run with `--apply` to execute."
        );
    }
}
