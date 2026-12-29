//! Disk-usage estimation for candidate directories.

use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::Path;

use walkdir::WalkDir;

/// Estimate allocated disk usage in bytes without following symlinks or
/// crossing filesystem boundaries. Mirrors `du -sk` semantics closely enough
/// for reporting while staying in-process.
pub fn directory_size(path: &Path) -> u64 {
    let Ok(root_meta) = fs::symlink_metadata(path) else {
        return 0;
    };
    let root_device = root_meta.dev();

    let mut total = 0u64;
    let walker = WalkDir::new(path)
        .follow_links(false)
        .into_iter()
        .filter_entry(|entry| {
            if entry.depth() == 0 {
                return true;
            }
            if entry.file_type().is_symlink() {
                return true;
            }
            match entry.metadata() {
                Ok(meta) => meta.dev() == root_device,
                Err(_) => false,
            }
        });

    for entry in walker.flatten() {
        if let Ok(meta) = entry.metadata() {
            total = total.saturating_add(meta.blocks().saturating_mul(512));
        }
    }
    total
}
