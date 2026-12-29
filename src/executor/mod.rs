//! Deletion and maintenance execution.
//!
//! This module is deliberately separate from scanning. Only items here have
//! the authority to remove paths; callers must pass explicit candidate
//! selections and a [`SafetyPolicy`] for re-validation.

pub mod container;
pub mod filesystem;
pub mod system;

use crate::analyzer::Candidate;
use crate::safety::SafetyPolicy;

/// Result of attempting to delete one selected candidate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeleteOutcome {
    /// The directory was removed successfully.
    Deleted,
    /// Safety validation rejected the path; nothing was deleted.
    Skipped(String),
    /// Deletion was attempted but failed.
    Failed(String),
}

/// Per-candidate result recorded during execution.
#[derive(Debug, Clone)]
pub struct DeleteResult {
    /// Path of the selected candidate.
    pub path: std::path::PathBuf,
    /// Size measured during scanning.
    pub size_bytes: u64,
    /// Whether deletion succeeded, was skipped, or failed.
    pub outcome: DeleteOutcome,
}

/// Outcome of one system or container maintenance step.
#[derive(Debug, Clone)]
pub struct MaintenanceStep {
    /// Whether the maintenance command exited successfully.
    pub success: bool,
    /// Human-readable output for this step.
    pub output: String,
}

/// Aggregated results for a candidate deletion batch.
#[derive(Debug, Clone, Default)]
pub struct ExecutionSummary {
    /// Individual candidate outcomes in selection order.
    pub results: Vec<DeleteResult>,
    /// Number of deleted candidates.
    pub deleted: usize,
    /// Number of skipped or failed candidates.
    pub failed: usize,
    /// Estimated bytes reclaimed by successful deletions.
    pub reclaimed_bytes: u64,
}

/// Execute deletion for explicitly selected candidates.
///
/// The scanner never reaches this module. Each candidate is re-validated by
/// the safety policy and then removed with a descriptor-relative,
/// no-symlink-follow recursive delete that refuses to cross filesystems.
///
/// `selected_indices` are zero-based indices into `candidates`. Out-of-range
/// indices are ignored.
pub fn execute_candidates(
    candidates: &[Candidate],
    selected_indices: &[usize],
    policy: &SafetyPolicy,
) -> ExecutionSummary {
    let mut summary = ExecutionSummary::default();

    for &index in selected_indices {
        let Some(candidate) = candidates.get(index) else {
            continue;
        };

        let outcome = match policy.validate_for_deletion(
            &candidate.path,
            candidate.category,
            candidate.identity,
        ) {
            Err(err) => DeleteOutcome::Skipped(format!("invalid or unsafe path ({err})")),
            Ok(()) => match filesystem::delete_directory(&candidate.path, candidate.identity) {
                Ok(()) => DeleteOutcome::Deleted,
                Err(err) => DeleteOutcome::Failed(err.to_string()),
            },
        };

        match outcome {
            DeleteOutcome::Deleted => {
                summary.deleted += 1;
                summary.reclaimed_bytes =
                    summary.reclaimed_bytes.saturating_add(candidate.size_bytes);
            }
            DeleteOutcome::Skipped(_) | DeleteOutcome::Failed(_) => {
                summary.failed += 1;
            }
        }

        summary.results.push(DeleteResult {
            path: candidate.path.clone(),
            size_bytes: candidate.size_bytes,
            outcome,
        });
    }

    summary
}
