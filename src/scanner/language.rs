//! Global language and package-manager cache discovery.

use std::path::Path;

use crate::config::Category;
use crate::scanner::Collector;

const RELATIVE_CACHE_DIRS: &[&str] = &[
    ".cache/go-build",
    "go/pkg/mod/cache",
    ".cargo/registry/cache",
    ".cargo/git/checkouts",
    ".cache/zig",
    ".npm/_cacache",
    ".cache/yarn",
    ".cache/pnpm",
    ".bun/install/cache",
    ".cache/pip",
    ".cache/uv",
    ".cache/poetry",
    ".gradle/caches",
    ".m2/repository",
];

/// Register known language cache directories under `home`.
pub fn scan(home: &Path, collector: &mut Collector<'_>) {
    for relative in RELATIVE_CACHE_DIRS {
        collector.add(&home.join(relative), Category::Language);
    }
}
