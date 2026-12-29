//! Candidate measurement and ranking.
//!
//! The analyzer consumes read-only discoveries from [`crate::scanner`] and
//! produces [`Candidate`] values with allocated sizes, ready for display and
//! explicit selection.

pub mod size;

use std::path::PathBuf;

use crate::config::Category;
use crate::safety::FileIdentity;
use crate::scanner::Discovered;

/// A scanned directory candidate with its measured size and identity.
///
/// The [`Candidate::identity`] captured during scanning is later compared
/// against the live filesystem immediately before deletion.
#[derive(Debug, Clone)]
pub struct Candidate {
    /// Canonical absolute path of the candidate directory.
    pub path: PathBuf,
    /// Category that discovered this candidate.
    pub category: Category,
    /// Estimated allocated disk usage in bytes.
    pub size_bytes: u64,
    /// Filesystem identity `(device, inode)` observed during scanning.
    pub identity: FileIdentity,
}

/// Measure discovered directories, apply the minimum-size filter, and sort
/// largest-first (path order is the deterministic tie-breaker).
pub fn analyze(discovered: Vec<Discovered>, min_size_mb: u64) -> Vec<Candidate> {
    let min_bytes = min_size_mb.saturating_mul(1024 * 1024);

    let mut candidates: Vec<Candidate> = discovered
        .into_iter()
        .filter_map(|item| {
            let size_bytes = size::directory_size(&item.path);
            if size_bytes < min_bytes {
                return None;
            }
            Some(Candidate {
                path: item.path,
                category: item.category,
                size_bytes,
                identity: item.identity,
            })
        })
        .collect();

    candidates.sort_by(|a, b| {
        b.size_bytes
            .cmp(&a.size_bytes)
            .then_with(|| a.path.cmp(&b.path))
    });

    candidates
}
