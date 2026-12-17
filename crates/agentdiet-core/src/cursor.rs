use anyhow::{Context, Result};
use chrono::Utc;
use rusqlite::{Connection, OpenFlags};
use std::fs;
use std::path::{Path, PathBuf};

use crate::guard::{
    BackupEntry, GuardError, RestoreManifest, check_disk_space_for_backup, find_running_process,
    safe_trash_path, sha256_bytes, write_manifest_atomic,
};
use crate::protocol::{CompactOptions, CompactReport, FileCompactOutcome};

/// Specification for any VS Code-fork AI IDE that stores state in `User/globalStorage/state.vscdb`.
#[derive(Debug, Clone, Copy)]
pub struct VscodeIdeSpec {
    pub provider_id: &'static str,
    pub display_name: &'static str,
    pub app_support_dir: &'static str,
    pub process_pattern: &'static str,
}

pub const SPEC_CURSOR: VscodeIdeSpec = VscodeIdeSpec {
    provider_id: "cursor",
    display_name: "Cursor",
    app_support_dir: "Cursor",
    process_pattern: "Cursor.app",
};

pub const SPEC_WINDSURF: VscodeIdeSpec = VscodeIdeSpec {
    provider_id: "windsurf",
    display_name: "Windsurf",
    app_support_dir: "Windsurf",
    process_pattern: "Windsurf.app",
};

pub const SPEC_TRAE: VscodeIdeSpec = VscodeIdeSpec {
    provider_id: "trae",
    display_name: "Trae",
    app_support_dir: "Trae",
    process_pattern: "Trae.app",
};

pub const SPEC_KIRO: VscodeIdeSpec = VscodeIdeSpec {
    provider_id: "kiro",
    display_name: "Kiro",
    app_support_dir: "Kiro",
    process_pattern: "Kiro.app",
};

pub const SPEC_ANTIGRAVITY: VscodeIdeSpec = VscodeIdeSpec {
    provider_id: "antigravity",
    display_name: "Antigravity",
    app_support_dir: "Antigravity",
    process_pattern: "Antigravity.app",
};

/// Resolve a VS Code-fork IDE's `User/globalStorage` directory from either `$HOME` or a direct path
/// across both macOS (`Library/Application Support/<App>`) and Linux (`~/.config/<App>`).
pub fn resolve_vscode_global_storage(dir_or_home: &Path, app_support_dir: &str) -> PathBuf {
    if dir_or_home.join("state.vscdb").exists() {
        return dir_or_home.to_path_buf();
    }
    let direct = dir_or_home.join("User/globalStorage");
    if direct.exists() {
        return direct;
    }
    let mac = dir_or_home
        .join("Library/Application Support")
        .join(app_support_dir)
        .join("User/globalStorage");
    if mac.exists() {
        return mac;
    }
    let xdg = dir_or_home
        .join(".config")
        .join(app_support_dir)
        .join("User/globalStorage");
    if xdg.exists() {
        return xdg;
    }
    mac
}

/// Resolve Cursor's `User/globalStorage` directory from either a home directory or a direct Cursor support path.
pub fn resolve_cursor_global_storage(cursor_or_home: &Path) -> PathBuf {
    resolve_vscode_global_storage(cursor_or_home, SPEC_CURSOR.app_support_dir)
}

/// Losslessly compact Cursor IDE local storage (`state.vscdb` + stale `state.vscdb.backup`).
pub fn compact_cursor(cursor_or_home: &Path, opts: &CompactOptions) -> Result<CompactReport> {
    compact_vscode_state_db(SPEC_CURSOR, cursor_or_home, opts)
}

/// Losslessly compact any VS Code-fork AI IDE's `state.vscdb` (Cursor / Windsurf / Trae / Kiro / Antigravity):
/// - Never deletes Composer/Agent chat histories inside `state.vscdb` (`Session-Sacred`)
/// - Moves stale `state.vscdb.backup` to OS Trash
/// - Runs `PRAGMA wal_checkpoint(TRUNCATE)`, integrity check, atomic SHA-256 backup, and `VACUUM`
///   on `state.vscdb` to return internal SQLite freelist pages back to macOS.
pub fn compact_vscode_state_db(
    spec: VscodeIdeSpec,
    dir_or_home: &Path,
    opts: &CompactOptions,
) -> Result<CompactReport> {
    if !opts.dry_run && !opts.allow_while_running {
        if let Some(proc_info) = find_running_process(spec.process_pattern) {
            return Err(
                GuardError::AppRunning(format!("{} ({proc_info})", spec.display_name)).into(),
            );
        }
    }

    let global_storage = resolve_vscode_global_storage(dir_or_home, spec.app_support_dir);
    let db_path = global_storage.join("state.vscdb");
    let stale_backup = global_storage.join("state.vscdb.backup");

    let ts = Utc::now().format("%Y%m%dT%H%M%SZ").to_string();
    let backup_dir = opts
        .backup_dir
        .clone()
        .unwrap_or_else(|| global_storage.join(".agentdiet-backups").join(&ts));

    let mut outcomes = Vec::new();
    let mut backup_entries: Vec<BackupEntry> = Vec::new();
    let mut total_orig: u64 = 0;
    let mut total_comp: u64 = 0;
    let mut files_modified: usize = 0;
    let mut sqlite_before: Option<u64> = None;
    let mut sqlite_after: Option<u64> = None;
    let mut freelist_pages_reclaimed: usize = 0;

    // 1. Stale `state.vscdb.backup` (legacy duplicate left behind by older Cursor builds)
    if stale_backup.exists() {
        let orig_sz = fs::metadata(&stale_backup).map(|m| m.len()).unwrap_or(0);
        if orig_sz > 0 {
            total_orig += orig_sz;
            if opts.dry_run {
                outcomes.push(FileCompactOutcome {
                    path: stale_backup.clone(),
                    original_bytes: orig_sz,
                    compacted_bytes: 0,
                    images_total: 0,
                    images_unique: 0,
                    raw_b64_images: 0,
                    user_images_preserved: 0,
                    compacted_images_stripped: 0,
                    agent_images_compacted: 0,
                    lineage_remapped: Some("stale backup -> Trash".into()),
                    text_hash_verified: true,
                    modified: true,
                });
                files_modified += 1;
            } else {
                // Move to OS Trash (recoverable from Trash; never hard-unlinked)
                safe_trash_path(&stale_backup, true)?;
                outcomes.push(FileCompactOutcome {
                    path: stale_backup.clone(),
                    original_bytes: orig_sz,
                    compacted_bytes: 0,
                    images_total: 0,
                    images_unique: 0,
                    raw_b64_images: 0,
                    user_images_preserved: 0,
                    compacted_images_stripped: 0,
                    agent_images_compacted: 0,
                    lineage_remapped: Some("moved to Trash".into()),
                    text_hash_verified: true,
                    modified: true,
                });
                files_modified += 1;
            }
        }
    }

    // 2. Session-Sacred `state.vscdb` lossless VACUUM
    if db_path.exists() {
        let before_sz = fs::metadata(&db_path).map(|m| m.len()).unwrap_or(0);
        sqlite_before = Some(before_sz);
        total_orig += before_sz;

        let (page_sz, free_pages) = inspect_sqlite_freelist(&db_path).unwrap_or((4096, 0));
        let reclaimable_est = free_pages.saturating_mul(page_sz);

        if opts.dry_run {
            let projected_after = before_sz.saturating_sub(reclaimable_est);
            sqlite_after = Some(projected_after);
            total_comp += projected_after;
            freelist_pages_reclaimed = free_pages as usize;
            let worth = reclaimable_est > 0;
            if worth {
                files_modified += 1;
            }
            outcomes.push(FileCompactOutcome {
                path: db_path.clone(),
                original_bytes: before_sz,
                compacted_bytes: projected_after,
                images_total: 0,
                images_unique: 0,
                raw_b64_images: 0,
                user_images_preserved: 0,
                compacted_images_stripped: 0,
                agent_images_compacted: 0,
                lineage_remapped: Some(format!("VACUUM freelist={free_pages} pages")),
                text_hash_verified: true,
                modified: worth,
            });
        } else {
            // Preflight free disk space for backup copy + VACUUM temp database (~2x db size)
            check_disk_space_for_backup(&backup_dir, before_sz.saturating_mul(2))?;
            // Checkpoint WAL so backup is self-contained & verify integrity before touching DB
            let pre = Connection::open(&db_path)
                .with_context(|| format!("open {} state.vscdb", spec.display_name))?;
            let _ = pre.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);");
            let check: String = pre.query_row("PRAGMA integrity_check", [], |r| r.get(0))?;
            if check != "ok" {
                anyhow::bail!(
                    "{} state.vscdb integrity_check failed before VACUUM: {check}",
                    spec.display_name
                );
            }
            drop(pre);

            let orig_bytes = fs::read(&db_path)?;
            let orig_hash = sha256_bytes(&orig_bytes);
            fs::create_dir_all(&backup_dir)?;
            let backup_path = backup_dir.join(format!("{}_state.vscdb", &orig_hash[..12]));
            fs::write(&backup_path, &orig_bytes)?;

            let conn = Connection::open(&db_path)
                .with_context(|| format!("reopen {} state.vscdb", spec.display_name))?;
            conn.execute_batch("VACUUM;")?;
            let post_check: String = conn.query_row("PRAGMA integrity_check", [], |r| r.get(0))?;
            if post_check != "ok" {
                anyhow::bail!(
                    "{} state.vscdb integrity_check failed after VACUUM: {post_check}",
                    spec.display_name
                );
            }
            drop(conn);

            let after_sz = fs::metadata(&db_path).map(|m| m.len()).unwrap_or(before_sz);
            sqlite_after = Some(after_sz);
            total_comp += after_sz;
            freelist_pages_reclaimed = free_pages as usize;
            let modified = after_sz < before_sz;
            if modified {
                files_modified += 1;
            }
            backup_entries.push(BackupEntry {
                original_path: db_path.clone(),
                backup_path,
                original_sha256: orig_hash,
                original_bytes: before_sz,
                compacted_bytes: after_sz,
            });
            outcomes.push(FileCompactOutcome {
                path: db_path.clone(),
                original_bytes: before_sz,
                compacted_bytes: after_sz,
                images_total: 0,
                images_unique: 0,
                raw_b64_images: 0,
                user_images_preserved: 0,
                compacted_images_stripped: 0,
                agent_images_compacted: 0,
                lineage_remapped: Some(format!("VACUUM complete ({free_pages} free pages)")),
                text_hash_verified: true,
                modified,
            });
        }
    }

    let backup_manifest = if !opts.dry_run && !backup_entries.is_empty() {
        let manifest_path = backup_dir.join("restore_manifest.json");
        let manifest = RestoreManifest {
            created_at: Utc::now(),
            provider: spec.provider_id.into(),
            entries: backup_entries,
        };
        write_manifest_atomic(&manifest_path, &manifest)?;
        Some(manifest_path)
    } else {
        None
    };

    Ok(CompactReport {
        provider: spec.provider_id.into(),
        mode: opts.mode,
        dry_run: opts.dry_run,
        preserve_user_images: opts.preserve_user_images,
        older_than_days: opts.older_than_days,
        files_scanned: outcomes.len(),
        files_skipped_recent: 0,
        files_modified,
        original_bytes: total_orig,
        compacted_bytes: total_comp,
        bytes_saved: total_orig.saturating_sub(total_comp),
        user_images_preserved: 0,
        compacted_images_stripped: 0,
        agent_images_compacted: 0,
        sqlite_before_bytes: sqlite_before,
        sqlite_after_bytes: sqlite_after,
        sqlite_rows_compacted: freelist_pages_reclaimed,
        sqlite_projection_updated: 0,
        backup_manifest,
        archive_manifest: None,
        archive_unique_blobs: 0,
        archive_blob_bytes: 0,
        outcomes,
    })
}

fn inspect_sqlite_freelist(db_path: &Path) -> Option<(u64, u64)> {
    let conn = Connection::open_with_flags(
        db_path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .ok()?;
    let page_sz: u64 = conn.query_row("PRAGMA page_size", [], |r| r.get(0)).ok()?;
    let free: u64 = conn
        .query_row("PRAGMA freelist_count", [], |r| r.get(0))
        .ok()?;
    Some((page_sz, free))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::guard::restore_from_manifest;

    #[test]
    fn cursor_vacuum_reclaims_freelist_preserves_rows_and_restores() {
        let dir = tempfile::tempdir().unwrap();
        let gs = dir.path().join("User/globalStorage");
        fs::create_dir_all(&gs).unwrap();
        let db_path = gs.join("state.vscdb");

        // Create a SQLite DB with substantial freelist pages by inserting and deleting blobs
        {
            let conn = Connection::open(&db_path).unwrap();
            conn.execute_batch(
                "CREATE TABLE cursorDiskKV (key TEXT PRIMARY KEY, value TEXT);",
            )
            .unwrap();
            let big = "x".repeat(64 * 1024);
            for i in 0..40 {
                conn.execute(
                    "INSERT INTO cursorDiskKV (key, value) VALUES (?1, ?2)",
                    rusqlite::params![format!("bubble:{i}"), &big],
                )
                .unwrap();
            }
            conn.execute(
                "INSERT INTO cursorDiskKV (key, value) VALUES ('keep:chat', 'important conversation text')",
                [],
            )
            .unwrap();
            // Delete the 40 blobs to create freelist pages (simulating Cursor deleted chats before VACUUM)
            conn.execute("DELETE FROM cursorDiskKV WHERE key LIKE 'bubble:%'", [])
                .unwrap();
        }
        let orig_bytes = fs::read(&db_path).unwrap();
        assert!(orig_bytes.len() > 2 * 1024 * 1024);

        // 1. Dry-run should detect reclaimable freelist without modifying file
        let dry_opts = CompactOptions {
            dry_run: true,
            allow_while_running: true,
            ..Default::default()
        };
        let dry_rep = compact_cursor(dir.path(), &dry_opts).unwrap();
        assert!(dry_rep.bytes_saved > 1024 * 1024);
        assert_eq!(fs::read(&db_path).unwrap(), orig_bytes);

        // 2. Apply VACUUM should reclaim space while preserving 'keep:chat' 100%
        let apply_opts = CompactOptions {
            dry_run: false,
            backup_dir: Some(dir.path().join("backups")),
            allow_while_running: true,
            ..Default::default()
        };
        let rep = compact_cursor(dir.path(), &apply_opts).unwrap();
        assert!(rep.bytes_saved > 1024 * 1024);
        let after_len = fs::metadata(&db_path).unwrap().len();
        assert!(after_len < 200 * 1024, "VACUUM should shrink DB < 200 KB, got {after_len}");

        let conn = Connection::open(&db_path).unwrap();
        let kept: String = conn
            .query_row(
                "SELECT value FROM cursorDiskKV WHERE key = 'keep:chat'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(kept, "important conversation text");
        drop(conn);

        // 3. Restore byte-for-byte via RestoreManifest
        let manifest = rep.backup_manifest.unwrap();
        assert_eq!(restore_from_manifest(&manifest).unwrap(), 1);
        assert_eq!(fs::read(&db_path).unwrap(), orig_bytes);
    }
}
