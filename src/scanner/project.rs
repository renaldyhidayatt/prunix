//! Project artifact discovery under the configured scan root.

use std::ffi::OsStr;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::Path;

use walkdir::WalkDir;

use crate::config::Category;
use crate::scanner::Collector;

const ARTIFACT_NAMES: &[&str] = &[
    "target",
    "node_modules",
    "dist",
    "build",
    "out",
    ".next",
    ".nuxt",
    ".svelte-kit",
    ".turbo",
    ".parcel-cache",
    "coverage",
    "__pycache__",
    ".pytest_cache",
    ".mypy_cache",
    ".ruff_cache",
    ".tox",
    ".gradle",
];

/// Return `true` when a directory name matches a known build artifact pattern.
pub fn is_artifact_name(name: &OsStr) -> bool {
    let Some(name) = name.to_str() else {
        return false;
    };
    ARTIFACT_NAMES.contains(&name) || name.starts_with("cmake-build-")
}

/// Walk `root` for artifact directories without following symlinks or
/// crossing filesystem boundaries.
///
/// Matched artifact directories are pruned so nested artifacts are not
/// registered separately.
pub fn scan(root: &Path, collector: &mut Collector<'_>) {
    let Ok(root_meta) = fs::symlink_metadata(root) else {
        return;
    };
    let root_device = root_meta.dev();

    let mut walker = WalkDir::new(root)
        .follow_links(false)
        .sort_by_file_name()
        .into_iter();

    while let Some(entry) = walker.next() {
        let Ok(entry) = entry else {
            continue;
        };

        if entry.depth() == 0 {
            continue;
        }

        if entry.file_type().is_symlink() {
            continue;
        }

        let Ok(meta) = entry.metadata() else {
            continue;
        };

        // Never descend into another filesystem while scanning.
        if meta.dev() != root_device {
            if entry.file_type().is_dir() {
                walker.skip_current_dir();
            }
            continue;
        }

        if entry.file_type().is_dir() && is_artifact_name(entry.file_name()) {
            collector.add(entry.path(), Category::Project);
            // Matched artifacts are treated as a unit; nested artifacts do not
            // need to be scanned separately.
            walker.skip_current_dir();
        }
    }
}
