//! Docker and Podman builder cache / dangling image cleanup.

use std::process::Command;

use crate::executor::MaintenanceStep;
use crate::scanner::container::command_exists;

/// Prune builder caches and dangling images only. Volumes are never touched.
pub fn run_maintenance() -> Vec<MaintenanceStep> {
    let mut steps = Vec::new();

    for (program, label, failed_message) in [
        ("docker", "Docker", "Docker"),
        ("podman", "Podman", "Podman"),
    ] {
        if !command_exists(program) {
            continue;
        }
        steps.push(run_tool(
            program,
            &["builder", "prune", "-f"],
            &format!("{label} builder cache..."),
            &format!("{failed_message} builder cleanup failed."),
        ));
        steps.push(run_tool(
            program,
            &["image", "prune", "-f"],
            &format!("{label} dangling images..."),
            &format!("{failed_message} image cleanup failed."),
        ));
    }

    steps
}

fn run_tool(program: &str, args: &[&str], intro: &str, fail_message: &str) -> MaintenanceStep {
    match Command::new(program).args(args).output() {
        Ok(output) if output.status.success() => {
            let stdout = String::from_utf8_lossy(&output.stdout);
            let stderr = String::from_utf8_lossy(&output.stderr);
            let mut lines = vec![intro.to_string()];
            for text in [stdout.trim(), stderr.trim()] {
                if !text.is_empty() {
                    lines.push(text.to_string());
                }
            }
            MaintenanceStep {
                success: true,
                output: lines.join("\n"),
            }
        }
        Ok(output) => {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let mut lines = vec![intro.to_string(), fail_message.to_string()];
            if !stderr.trim().is_empty() {
                lines.push(stderr.trim().to_string());
            }
            MaintenanceStep {
                success: false,
                output: lines.join("\n"),
            }
        }
        Err(err) => MaintenanceStep {
            success: false,
            output: format!("{intro}\n{fail_message} ({err})"),
        },
    }
}
