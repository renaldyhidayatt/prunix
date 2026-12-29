//! User-level system cache discovery.

use std::path::Path;

use crate::config::Category;
use crate::scanner::Collector;

/// Register user-level system cache directories under `home`.
pub fn scan(home: &Path, collector: &mut Collector<'_>) {
    collector.add(&home.join(".cache/thumbnails"), Category::System);
}
