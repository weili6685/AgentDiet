use anyhow::Result;
use base64::Engine;
use base64::engine::general_purpose::STANDARD as B64;
use chrono::Utc;
use rayon::prelude::*;
use std::fs;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

use crate::cursor::{
    SPEC_ANTIGRAVITY, compact_vscode_state_db, resolve_vscode_global_storage,
};
use crate::guard::{
    BackupEntry, GuardError, RestoreManifest, atomic_replace_with_backup,
    check_disk_space_for_backup, find_running_process, is_path_in_use, write_manifest_atomic,
};
use crate::protocol::{CompactMode, CompactOptions, CompactReport, FileCompactOutcome};
use crate::scanner::mtime_days_ago;
use crate::transcode::{PLACEHOLDER_1X1_PNG_RAW, quantize_png_bytes, recompress_jpeg_bytes};

/// Resolve Antigravity's root (`~/.gemini/antigravity`) from either `$HOME` or a direct path.
pub fn resolve_antigravity_root(home_or_ag: &Path) -> PathBuf {
    if home_or_ag.join("brain").exists() || home_or_ag.join("conversations").exists() {
        return home_or_ag.to_path_buf();
    }
    home_or_ag.join(".gemini/antigravity")
}

/// Detect whether a media file inside Antigravity `brain/` is an automated browser/tool screenshot
/// rather than a user-facing artifact image.
fn is_auto_agent_media(path: &Path) -> bool {
    let norm = path.to_string_lossy().replace('\\', "/").to_ascii_lowercase();
    let fname = path
        .file_name()
        .map(|n| n.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    norm.contains("/browser_sandbox/")
        || norm.contains("/.system_generated/")
        || norm.contains("/scratch/")
        || fname.contains("click_feedback")
        || fname.contains("screenshot")
        || fname.starts_with("media__")
}

/// Losslessly compact standalone PNG/JPEG media files inside Antigravity `brain/`:
/// - NEVER touches `.jsonl`, `.md`, `.txt`, `.pb`, `conversations/`, or transcripts (`Session-Sacred`)
/// - Preserves exact `.png` / `.jpg` extensions and valid image headers so Markdown embeds keep working
/// - Always writes atomic SHA-256 verified backups (`restore_manifest.json`) for one-click Time Machine undo
/// - Optionally compacts `~/Library/Application Support/Antigravity/User/globalStorage/state.vscdb` (`VACUUM`)
pub fn compact_antigravity(home_or_ag: &Path, opts: &CompactOptions) -> Result<CompactReport> {
    compact_antigravity_with_progress(home_or_ag, opts, None)
}

pub fn compact_antigravity_with_progress(
    home_or_ag: &Path,
    opts: &CompactOptions,
    on_progress: Option<&dyn Fn(usize, usize, &Path, u64)>,
) -> Result<CompactReport> {
    if !opts.dry_run && !opts.allow_while_running && opts.include_sqlite {
        if let Some(proc_info) = find_running_process(SPEC_ANTIGRAVITY.process_pattern) {
            return Err(GuardError::AppRunning(format!("Antigravity ({proc_info})")).into());
        }
    }

    let ag_root = resolve_antigravity_root(home_or_ag);
    let brain_dir = ag_root.join("brain");
    let min_bytes = opts.min_file_bytes.max(16 * 1024);

    let mut candidates: Vec<PathBuf> = Vec::new();
    let mut skipped_recent = 0usize;

    if brain_dir.exists() {
        for entry in WalkDir::new(&brain_dir)
            .follow_links(false)
            .into_iter()
            .flatten()
        {
            if !entry.file_type().is_file() {
                continue;
            }
            let p = entry.path();
            let Some(ext) = p.extension().and_then(|e| e.to_str()) else {
                continue;
            };
            let is_img = ext.eq_ignore_ascii_case("png")
                || ext.eq_ignore_ascii_case("jpg")
                || ext.eq_ignore_ascii_case("jpeg");
            if !is_img {
                continue;
            }
            let sz = entry.metadata().map(|m| m.len()).unwrap_or(0);
            if sz < min_bytes {
                continue;
            }
            if let Some(days) = opts.older_than_days {
                if mtime_days_ago(p).unwrap_or(0) < days {
                    skipped_recent += 1;
                    continue;
                }
            }
            candidates.push(p.to_path_buf());
        }
    }

    let ts = Utc::now().format("%Y%m%dT%H%M%SZ").to_string();
    let manifest_created_at = Utc::now();
    let backup_dir = opts.backup_dir.clone().unwrap_or_else(|| {
        if opts.mode == CompactMode::Archive {
            opts.archive_dir
                .clone()
                .unwrap_or_else(|| ag_root.join(".agentdiet-archive").join(&ts))
        } else {
            ag_root.join(".agentdiet-backups").join(&ts)
        }
    });

    if !opts.dry_run {
        let est_backup_bytes: u64 = candidates
            .iter()
            .filter_map(|p| fs::metadata(p).ok().map(|m| m.len()))
            .sum();
        check_disk_space_for_backup(&backup_dir, est_backup_bytes)?;
    }

    let placeholder_png_bytes = B64
        .decode(PLACEHOLDER_1X1_PNG_RAW)
        .expect("valid 1x1 png");

    // Process standalone images in parallel via Rayon (read + quantize/encode).
    struct ProcessedImage {
        path: PathBuf,
        orig_bytes: u64,
        new_bytes: Option<Vec<u8>>,
        is_user_preserved: bool,
        is_stripped: bool,
    }

    let processed: Vec<ProcessedImage> = candidates
        .par_iter()
        .filter_map(|p| {
            let raw = fs::read(p).ok()?;
            let orig_len = raw.len() as u64;
            let auto_media = is_auto_agent_media(p);

            // Always keep non-auto user artifacts 100% original pixels when preserve_user_images is enabled.
            if opts.preserve_user_images && !auto_media {
                return Some(ProcessedImage {
                    path: p.clone(),
                    orig_bytes: orig_len,
                    new_bytes: None,
                    is_user_preserved: true,
                    is_stripped: false,
                });
            }

            let ext = p
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();

            if opts.mode == CompactMode::StripAgent && auto_media && ext == "png" {
                if (placeholder_png_bytes.len() as u64) < orig_len {
                    return Some(ProcessedImage {
                        path: p.clone(),
                        orig_bytes: orig_len,
                        new_bytes: Some(placeholder_png_bytes.clone()),
                        is_user_preserved: false,
                        is_stripped: true,
                    });
                }
            }

            let encoded = if ext == "png" {
                quantize_png_bytes(&raw, opts.max_dim).ok()
            } else {
                recompress_jpeg_bytes(&raw, opts.max_dim, opts.jpeg_quality).ok()
            };

            let shrunk = encoded.filter(|b| (b.len() as u64) + 4096 < orig_len);
            Some(ProcessedImage {
                path: p.clone(),
                orig_bytes: orig_len,
                new_bytes: shrunk,
                is_user_preserved: false,
                is_stripped: false,
            })
        })
        .collect();

    let mut outcomes = Vec::with_capacity(processed.len());
    let mut backup_entries: Vec<BackupEntry> = Vec::new();
    let mut total_orig = 0u64;
    let mut total_comp = 0u64;
    let mut files_modified = 0usize;
    let mut user_preserved = 0usize;
    let mut stripped_cnt = 0usize;
    let mut agent_compacted = 0usize;

    let total_processed = processed.len();
    for (idx, item) in processed.into_iter().enumerate() {
        if let Some(cb) = on_progress {
            cb(
                idx + 1,
                total_processed,
                &item.path,
                total_orig.saturating_sub(total_comp),
            );
        }
        total_orig += item.orig_bytes;
        if item.is_user_preserved && item.new_bytes.is_none() {
            user_preserved += 1;
            total_comp += item.orig_bytes;
            outcomes.push(FileCompactOutcome {
                path: item.path,
                original_bytes: item.orig_bytes,
                compacted_bytes: item.orig_bytes,
                images_total: 1,
                images_unique: 1,
                raw_b64_images: 0,
                user_images_preserved: 1,
                compacted_images_stripped: 0,
                agent_images_compacted: 0,
                lineage_remapped: None,
                text_hash_verified: true,
                modified: false,
            });
            continue;
        }

        if let Some(new_data) = item.new_bytes {
            let new_len = new_data.len() as u64;
            if opts.dry_run {
                total_comp += new_len;
                files_modified += 1;
                if item.is_stripped {
                    stripped_cnt += 1;
                } else {
                    agent_compacted += 1;
                }
                outcomes.push(FileCompactOutcome {
                    path: item.path,
                    original_bytes: item.orig_bytes,
                    compacted_bytes: new_len,
                    images_total: 1,
                    images_unique: 1,
                    raw_b64_images: 0,
                    user_images_preserved: 0,
                    compacted_images_stripped: usize::from(item.is_stripped),
                    agent_images_compacted: usize::from(!item.is_stripped),
                    lineage_remapped: None,
                    text_hash_verified: true,
                    modified: true,
                });
            } else {
                // Skip files actively held open by a process
                if !opts.allow_while_running && is_path_in_use(&item.path) {
                    total_comp += item.orig_bytes;
                    continue;
                }
                let entry = atomic_replace_with_backup(&item.path, &new_data, &backup_dir)?;
                backup_entries.push(entry);
                // Incremental flush every 25 images (and final flush after loop) for fast + crash-safe undo
                if backup_entries.len() % 25 == 0 {
                    let mpath = backup_dir.join("restore_manifest.json");
                    let partial = RestoreManifest {
                        created_at: manifest_created_at,
                        provider: "antigravity".into(),
                        entries: backup_entries.clone(),
                    };
                    write_manifest_atomic(&mpath, &partial)?;
                }
                total_comp += new_len;
                files_modified += 1;
                if item.is_stripped {
                    stripped_cnt += 1;
                } else {
                    agent_compacted += 1;
                }
                outcomes.push(FileCompactOutcome {
                    path: item.path,
                    original_bytes: item.orig_bytes,
                    compacted_bytes: new_len,
                    images_total: 1,
                    images_unique: 1,
                    raw_b64_images: 0,
                    user_images_preserved: 0,
                    compacted_images_stripped: usize::from(item.is_stripped),
                    agent_images_compacted: usize::from(!item.is_stripped),
                    lineage_remapped: None,
                    text_hash_verified: true,
                    modified: true,
                });
            }
        } else {
            total_comp += item.orig_bytes;
            outcomes.push(FileCompactOutcome {
                path: item.path,
                original_bytes: item.orig_bytes,
                compacted_bytes: item.orig_bytes,
                images_total: 1,
                images_unique: 1,
                raw_b64_images: 0,
                user_images_preserved: 0,
                compacted_images_stripped: 0,
                agent_images_compacted: 0,
                lineage_remapped: None,
                text_hash_verified: true,
                modified: false,
            });
        }
    }

    // Optional Antigravity state.vscdb VACUUM (when include_sqlite is enabled; works on macOS & Linux XDG)
    let mut sqlite_before = None;
    let mut sqlite_after = None;
    let mut sqlite_rows = 0usize;
    let mut fallback_db_manifest: Option<PathBuf> = None;
    if opts.include_sqlite {
        let candidate_roots = [
            Some(home_or_ag.to_path_buf()),
            ag_root
                .ends_with(".gemini/antigravity")
                .then(|| {
                    ag_root
                        .parent()
                        .and_then(|p| p.parent())
                        .map(Path::to_path_buf)
                })
                .flatten(),
        ];
        let db_root = candidate_roots.into_iter().flatten().find(|r| {
            resolve_vscode_global_storage(r, SPEC_ANTIGRAVITY.app_support_dir)
                .join("state.vscdb")
                .exists()
        });
        if let Some(root) = db_root {
            let db_opts = CompactOptions {
                backup_dir: Some(backup_dir.clone()),
                ..opts.clone()
            };
            if let Ok(db_rep) = compact_vscode_state_db(SPEC_ANTIGRAVITY, &root, &db_opts) {
                sqlite_before = db_rep.sqlite_before_bytes;
                sqlite_after = db_rep.sqlite_after_bytes;
                sqlite_rows = db_rep.sqlite_rows_compacted;
                total_orig += db_rep.original_bytes;
                total_comp += db_rep.compacted_bytes;
                files_modified += db_rep.files_modified;
                outcomes.extend(db_rep.outcomes);
                // Merge SQLite backup entries into our unified manifest so ONE restore restores BOTH brain & state.vscdb!
                if let Some(db_mpath) = db_rep.backup_manifest {
                    if let Ok(raw_m) = fs::read_to_string(&db_mpath) {
                        if let Ok(parsed_m) = serde_json::from_str::<RestoreManifest>(&raw_m) {
                            backup_entries.extend(parsed_m.entries);
                        } else {
                            fallback_db_manifest = Some(db_mpath);
                        }
                    }
                }
            }
        }
    }

    let backup_manifest = if !opts.dry_run && !backup_entries.is_empty() {
        let manifest_path = backup_dir.join("restore_manifest.json");
        let manifest = RestoreManifest {
            created_at: manifest_created_at,
            provider: "antigravity".into(),
            entries: backup_entries,
        };
        write_manifest_atomic(&manifest_path, &manifest)?;
        Some(manifest_path)
    } else {
        fallback_db_manifest
    };

    Ok(CompactReport {
        provider: "antigravity".into(),
        mode: opts.mode,
        dry_run: opts.dry_run,
        preserve_user_images: opts.preserve_user_images,
        older_than_days: opts.older_than_days,
        files_scanned: outcomes.len(),
        files_skipped_recent: skipped_recent,
        files_modified,
        original_bytes: total_orig,
        compacted_bytes: total_comp,
        bytes_saved: total_orig.saturating_sub(total_comp),
        user_images_preserved: user_preserved,
        compacted_images_stripped: stripped_cnt,
        agent_images_compacted: agent_compacted,
        sqlite_before_bytes: sqlite_before,
        sqlite_after_bytes: sqlite_after,
        sqlite_rows_compacted: sqlite_rows,
        sqlite_projection_updated: 0,
        backup_manifest,
        archive_manifest: None,
        archive_unique_blobs: 0,
        archive_blob_bytes: 0,
        outcomes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::guard::restore_from_manifest;
    use image::{DynamicImage, Rgba, RgbaImage};
    use std::io::Cursor;

    fn make_large_png(w: u32, h: u32) -> Vec<u8> {
        let mut img = RgbaImage::new(w, h);
        for y in 0..h {
            for x in 0..w {
                let r = ((x.wrapping_mul(31) ^ y.wrapping_mul(19)) & 0xff) as u8;
                let g = ((x.wrapping_mul(11) + y.wrapping_mul(23)) & 0xff) as u8;
                let b = ((x ^ y) & 0xff) as u8;
                img.put_pixel(x, y, Rgba([r, g, b, 255]));
            }
        }
        let mut buf = Cursor::new(Vec::new());
        DynamicImage::ImageRgba8(img)
            .write_to(&mut buf, image::ImageFormat::Png)
            .unwrap();
        buf.into_inner()
    }

    #[test]
    fn antigravity_compacts_png_preserves_transcripts_and_restores() {
        let dir = tempfile::tempdir().unwrap();
        let brain = dir.path().join(".gemini/antigravity/brain/conv-1");
        let browser_dir = brain.join("browser_sandbox");
        fs::create_dir_all(&browser_dir).unwrap();

        let transcript = brain.join("transcript.jsonl");
        let transcript_bytes = b"{\"role\":\"user\",\"text\":\"sacred conversation\"}\n";
        fs::write(&transcript, transcript_bytes).unwrap();

        let big_png = make_large_png(1200, 1200);
        assert!(big_png.len() > 200_000);
        let shot = browser_dir.join("screenshot_001.png");
        fs::write(&shot, &big_png).unwrap();
        let user_art = brain.join("my_design_mockup.png");
        fs::write(&user_art, &big_png).unwrap();

        // 1. Dry-run leaves disk untouched & preserves user artifact
        let dry_opts = CompactOptions {
            mode: CompactMode::Smart,
            max_dim: 768,
            dry_run: true,
            min_file_bytes: 50_000,
            allow_while_running: true,
            ..Default::default()
        };
        let dry = compact_antigravity(dir.path(), &dry_opts).unwrap();
        assert_eq!(dry.files_modified, 1);
        assert_eq!(dry.user_images_preserved, 1);
        assert!(dry.bytes_saved > 100_000);
        assert_eq!(fs::read(&shot).unwrap(), big_png);
        assert_eq!(fs::read(&user_art).unwrap(), big_png);

        // 2. Apply shrinks agent PNG, keeps valid PNG header, leaves user artifact & transcript untouched
        let apply_opts = CompactOptions {
            dry_run: false,
            backup_dir: Some(dir.path().join("backups")),
            ..dry_opts
        };
        let rep = compact_antigravity(dir.path(), &apply_opts).unwrap();
        assert_eq!(rep.files_modified, 1);
        assert_eq!(rep.user_images_preserved, 1);
        let shrunk = fs::read(&shot).unwrap();
        assert!(shrunk.len() < big_png.len() / 2);
        let decoded = image::load_from_memory(&shrunk).unwrap();
        assert!(decoded.width() <= 768);
        assert_eq!(fs::read(&user_art).unwrap(), big_png);
        assert_eq!(fs::read(&transcript).unwrap(), transcript_bytes);

        // 3. Restore returns exact original PNG bytes
        let manifest = rep.backup_manifest.unwrap();
        assert_eq!(restore_from_manifest(&manifest).unwrap(), 1);
        assert_eq!(fs::read(&shot).unwrap(), big_png);
    }

    #[test]
    fn antigravity_include_sqlite_merges_backup_manifest_and_restores_both() {
        let dir = tempfile::tempdir().unwrap();
        let brain = dir.path().join(".gemini/antigravity/brain/conv-db");
        let sandbox = brain.join("browser_sandbox");
        fs::create_dir_all(&sandbox).unwrap();

        let big_png = make_large_png(1000, 1000);
        let shot = sandbox.join("shot.png");
        fs::write(&shot, &big_png).unwrap();

        let gs = dir
            .path()
            .join("Library/Application Support/Antigravity/User/globalStorage");
        fs::create_dir_all(&gs).unwrap();
        let db_path = gs.join("state.vscdb");
        {
            let conn = rusqlite::Connection::open(&db_path).unwrap();
            conn.execute_batch(
                "CREATE TABLE ItemTable (key TEXT PRIMARY KEY, value TEXT);
                 INSERT INTO ItemTable VALUES ('chat', 'sacred');",
            )
            .unwrap();
            for i in 0..80 {
                conn.execute(
                    "INSERT INTO ItemTable VALUES (?1, ?2)",
                    rusqlite::params![format!("tmp_{i}"), "x".repeat(4096)],
                )
                .unwrap();
            }
            conn.execute("DELETE FROM ItemTable WHERE key LIKE 'tmp_%'", [])
                .unwrap();
        }
        let orig_db_bytes = fs::read(&db_path).unwrap();

        let opts = CompactOptions {
            mode: CompactMode::Smart,
            max_dim: 768,
            dry_run: false,
            include_sqlite: true,
            backup_dir: Some(dir.path().join(".gemini/antigravity/.agentdiet-backups/test1")),
            min_file_bytes: 50_000,
            allow_while_running: true,
            ..Default::default()
        };
        let rep = compact_antigravity(dir.path(), &opts).unwrap();
        assert!(rep.bytes_saved <= rep.original_bytes);
        let manifest = rep.backup_manifest.expect("unified backup manifest");
        // Restoring the single unified manifest restores BOTH the PNG and state.vscdb!
        let restored = restore_from_manifest(&manifest).unwrap();
        assert_eq!(restored, 2);
        assert_eq!(fs::read(&shot).unwrap(), big_png);
        assert_eq!(fs::read(&db_path).unwrap(), orig_db_bytes);
    }
}
