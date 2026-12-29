//! Human-readable table output and structured JSON scan reports.

pub mod table;

use crate::analyzer::Candidate;
use crate::config::Config;
use crate::scanner::container::ContainerReport;

/// Return the candidates that are actually eligible for display/selection.
pub fn displayed_candidates(candidates: &[Candidate], limit: usize) -> &[Candidate] {
    if limit > 0 && limit < candidates.len() {
        &candidates[..limit]
    } else {
        candidates
    }
}

/// Build a pretty-printed structured JSON scan report.
///
/// Includes configuration metadata, candidate counts, sizes, candidate
/// entries, and optional container storage information.
pub fn json_report(
    config: &Config,
    candidates: &[Candidate],
    displayed: &[Candidate],
    container: Option<&ContainerReport>,
) -> anyhow::Result<String> {
    let total_bytes: u64 = displayed.iter().fold(0u64, |acc, candidate| {
        acc.saturating_add(candidate.size_bytes)
    });

    let candidate_values: Vec<_> = displayed
        .iter()
        .map(|candidate| {
            serde_json::json!({
                "path": candidate.path.display().to_string(),
                "category": candidate.category,
                "size_bytes": candidate.size_bytes,
                "size_human": table::human_size(candidate.size_bytes),
            })
        })
        .collect();

    let report = serde_json::json!({
        "version": env!("CARGO_PKG_VERSION"),
        "root": config.root.display().to_string(),
        "home": config.home.display().to_string(),
        "category": config.category,
        "mode": if config.execute { "execute" } else { "dry-run" },
        "min_size_mb": config.min_size_mb,
        "limit": config.limit,
        "candidates_scanned": candidates.len(),
        "eligible_candidates": displayed.len(),
        "excluded_by_limit": candidates.len().saturating_sub(displayed.len()),
        "estimated_reclaimable_bytes": total_bytes,
        "estimated_reclaimable_human": table::human_size(total_bytes),
        "candidates": candidate_values,
        "container": container,
    });

    Ok(serde_json::to_string_pretty(&report)?)
}
