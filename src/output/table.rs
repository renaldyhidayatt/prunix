//! Terminal table, summary, and maintenance output formatting.

use humansize::{FormatSizeOptions, WINDOWS, format_size};

use crate::analyzer::Candidate;
use crate::config::Config;
use crate::executor::{DeleteOutcome, ExecutionSummary, MaintenanceStep};
use crate::scanner::container::ContainerReport;

/// Format a byte count as a human-readable size (base 1024, one decimal).
pub fn human_size(bytes: u64) -> String {
    format_size(bytes, FormatSizeOptions::from(WINDOWS).decimal_places(1))
}

/// Print the tool version, scan root, category, and dry-run/execute mode.
pub fn print_header(version: &str, config: &Config) {
    println!("Linux Development Cleaner v{version}");
    println!("Root:     {}", config.root.display());
    println!("Category: {}", config.category);
    println!(
        "Mode:     {}",
        if config.execute { "EXECUTE" } else { "DRY-RUN" }
    );
}

/// Print the candidate table and estimated reclaimable size.
///
/// `scanned` is the number of candidates remaining after minimum-size
/// filtering; `displayed` is the subset allowed by `--limit`.
pub fn print_candidates(displayed: &[Candidate], scanned: usize) {
    let total_bytes: u64 = displayed.iter().fold(0u64, |acc, candidate| {
        acc.saturating_add(candidate.size_bytes)
    });

    println!();
    println!("{:<5} {:<10} {:<10} PATH", "#", "SIZE", "CATEGORY");
    println!("--------------------------------------------------------------------------");

    for (index, candidate) in displayed.iter().enumerate() {
        println!(
            "{:<5} {:<10} {:<10} {}",
            index + 1,
            human_size(candidate.size_bytes),
            candidate.category,
            candidate.path.display()
        );
    }

    println!();
    println!("Candidates scanned: {scanned}");
    println!("Eligible candidates: {}", displayed.len());
    println!("Estimated reclaimable: {}", human_size(total_bytes));

    let excluded = scanned.saturating_sub(displayed.len());
    if excluded > 0 {
        println!("{excluded} candidates excluded by --limit");
    }
}

/// Print Docker/Podman storage usage and the cleanup scope.
pub fn print_container_report(report: &ContainerReport) {
    println!();
    println!("[CONTAINER] Container storage overview");

    println!();
    println!("Docker:");
    print_tool_output(&report.docker);

    println!();
    println!("Podman:");
    print_tool_output(&report.podman);

    println!();
    println!("Eligible cleanup:");
    println!("  - Docker builder cache");
    println!("  - Docker dangling images");
    println!("  - Podman builder cache");
    println!("  - Podman dangling images");
    println!();
    println!("Excluded:");
    println!("  - Persistent volumes");
    println!("  - Running containers");
    println!("  - VM disks");
    println!("  - Non-dangling images");
}

fn print_tool_output(tool: &crate::scanner::container::ContainerToolReport) {
    if tool.output.is_empty() {
        println!("(no output)");
    } else {
        println!("{}", tool.output);
    }
}

/// Print per-candidate deletion results and the cleanup summary.
///
/// In JSON mode, execution output is routed to stderr so stdout remains valid
/// JSON.
pub fn print_execution_results(summary: &ExecutionSummary, json_mode: bool) {
    let emit = |line: &str| {
        if json_mode {
            eprintln!("{line}");
        } else {
            println!("{line}");
        }
    };

    for result in &summary.results {
        match &result.outcome {
            DeleteOutcome::Deleted => emit(&format!(
                "DELETED {:<10} {}",
                human_size(result.size_bytes),
                result.path.display()
            )),
            DeleteOutcome::Skipped(_) => {
                eprintln!("SKIP  invalid or unsafe path: {}", result.path.display());
            }
            DeleteOutcome::Failed(_) => {
                eprintln!("FAILED  {}", result.path.display());
            }
        }
    }

    emit("");
    emit("Directory cleanup summary:");
    emit(&format!("Deleted: {}", summary.deleted));
    emit(&format!("Failed: {}", summary.failed));
    emit(&format!(
        "Estimated reclaimed: {}",
        human_size(summary.reclaimed_bytes)
    ));
}

/// Print a system or container maintenance section and its steps.
///
/// In JSON mode, output is routed to stderr so stdout remains valid JSON.
pub fn print_maintenance(section: &str, steps: &[MaintenanceStep], json_mode: bool) {
    let emit = |line: &str| {
        if json_mode {
            eprintln!("{line}");
        } else {
            println!("{line}");
        }
    };

    emit("");
    emit(&format!("[{section}] Maintenance"));
    for step in steps {
        for line in step.output.lines() {
            if !line.is_empty() {
                emit(line);
            }
        }
    }
}
