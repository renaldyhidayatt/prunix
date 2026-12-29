//! Read-only candidate discovery across projects, caches, and containers.
//!
//! Scanner modules never mutate the filesystem. They validate directory
//! candidates through [`crate::safety::SafetyPolicy`] and hand canonical
//! [`Discovered`] entries to the analyzer.

pub mod container;
pub mod language;
pub mod project;
pub mod system;

use std::collections::HashSet;
use std::path::Path;

use crate::config::{Category, Config};
use crate::safety::{FileIdentity, SafetyPolicy};

/// A validated directory discovered during a read-only scan.
#[derive(Debug, Clone)]
pub struct Discovered {
    /// Canonical absolute path of the candidate directory.
    pub path: std::path::PathBuf,
    /// Category that discovered the candidate.
    pub category: Category,
    /// Filesystem identity observed during scanning.
    pub identity: FileIdentity,
}

/// Output of a complete scan pass.
#[derive(Debug, Default)]
pub struct ScanResult {
    /// Canonicalized candidates in discovery order.
    pub discovered: Vec<Discovered>,
    /// Human-readable progress lines for the report.
    pub logs: Vec<String>,
}

/// Deduplicating candidate collector backed by a [`SafetyPolicy`].
pub struct Collector<'a> {
    policy: &'a SafetyPolicy,
    seen: HashSet<std::path::PathBuf>,
    discovered: Vec<Discovered>,
}

impl<'a> Collector<'a> {
    /// Create a collector that validates candidates with `policy`.
    pub fn new(policy: &'a SafetyPolicy) -> Self {
        Self {
            policy,
            seen: HashSet::new(),
            discovered: Vec::new(),
        }
    }

    /// Register a candidate if it is a safe, canonical directory that has not
    /// been seen before. Invalid paths are silently skipped, matching the
    /// original scanner's tolerant behavior.
    pub fn add(&mut self, path: &Path, category: Category) {
        let Ok((canonical, identity)) = self.policy.validate_scan_candidate(path, category) else {
            return;
        };
        if self.seen.insert(canonical.clone()) {
            self.discovered.push(Discovered {
                path: canonical,
                category,
                identity,
            });
        }
    }

    /// Consume the collector and return discovered candidates.
    pub fn into_discovered(self) -> Vec<Discovered> {
        self.discovered
    }
}

/// Run all scanners enabled by `config.category`.
///
/// This function is read-only: nothing in the scanner module can mutate the
/// filesystem. Invalid candidates are skipped rather than aborting the scan.
pub fn scan(config: &Config) -> ScanResult {
    let policy = SafetyPolicy::new(config.root.clone(), config.home.clone());
    let mut collector = Collector::new(&policy);
    let mut logs = Vec::new();

    if config.category.includes_project() {
        logs.push(format!("[PROJECT] Scanning {}", config.root.display()));
        project::scan(&config.root, &mut collector);
    }

    if config.category.includes_language() {
        logs.push("[LANGUAGE] Scanning global caches".to_string());
        language::scan(&config.home, &mut collector);
    }

    if config.category.includes_system() {
        logs.push("[SYSTEM] Scanning user system caches".to_string());
        system::scan(&config.home, &mut collector);
    }

    ScanResult {
        discovered: collector.into_discovered(),
        logs,
    }
}
