use rayon::prelude::*;
use std::fs;
use std::path::Path;
use walkdir::WalkDir;

#[cfg(unix)]
use std::os::unix::fs::MetadataExt;

/// Return physical bytes allocated on disk (`st_blocks * 512` on Unix/APFS to avoid sparse-file inflation).
pub fn file_physical_bytes(meta: &fs::Metadata) -> u64 {
    #[cfg(unix)]
    {
        meta.blocks().saturating_mul(512)
    }
    #[cfg(not(unix))]
    {
        meta.len()
    }
}

/// Parallel physical disk usage calculator (does not follow symlinks).
pub fn dir_physical_bytes(path: &Path) -> u64 {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return 0;
    };
    if meta.file_type().is_symlink() {
        return 0;
    }
    if meta.is_file() {
        return file_physical_bytes(&meta);
    }
    if !meta.is_dir() {
        return 0;
    }

    let entries: Vec<_> = match fs::read_dir(path) {
        Ok(rd) => rd.filter_map(|e| e.ok()).collect(),
        Err(_) => return 0,
    };

    entries
        .par_iter()
        .map(|entry| {
            let p = entry.path();
            let Ok(m) = fs::symlink_metadata(&p) else {
                return 0;
            };
            if m.file_type().is_symlink() {
                return 0;
            }
            if m.is_file() {
                return file_physical_bytes(&m);
            }
            if m.is_dir() {
                return WalkDir::new(&p)
                    .follow_links(false)
                    .into_iter()
                    .filter_map(|e| e.ok())
                    .filter_map(|e| e.metadata().ok())
                    .filter(|m| m.is_file())
                    .map(|m| file_physical_bytes(&m))
                    .sum();
            }
            0
        })
        .sum()
}

pub fn mtime_days_ago(path: &Path) -> Option<u64> {
    let meta = fs::symlink_metadata(path).ok()?;
    let modified = meta.modified().ok()?;
    let elapsed = modified.elapsed().ok()?;
    Some(elapsed.as_secs() / 86_400)
}
