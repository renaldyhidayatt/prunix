//! Linux system maintenance: APT archive cleanup and systemd journal vacuum.

use std::process::Command;

use crate::executor::MaintenanceStep;
use crate::scanner::container::command_exists;

/// Run Linux-only system maintenance directly via `Command` (never a shell).
pub fn run_maintenance() -> Vec<MaintenanceStep> {
    let mut steps = Vec::new();

    if command_exists("apt-get") {
        steps.push(run_sudo(
            "Cleaning APT package archive cache...",
            &["apt-get", "clean"],
            "APT cache cleaned.",
            "APT cleanup failed or skipped.",
        ));
    }

    if command_exists("journalctl") {
        steps.push(run_sudo(
            "Vacuuming systemd journal (older than 7 days)...",
            &["journalctl", "--vacuum-time=7d"],
            "Journal vacuum completed.",
            "Journal cleanup failed or skipped.",
        ));
    }

    steps
}

fn run_sudo(
    intro: &str,
    args: &[&str],
    success_message: &str,
    fail_message: &str,
) -> MaintenanceStep {
    match Command::new("sudo").args(args).output() {
        Ok(output) if output.status.success() => MaintenanceStep {
            success: true,
            output: combine_message(intro, success_message, &output),
        },
        Ok(output) => MaintenanceStep {
            success: false,
            output: combine_message(intro, fail_message, &output),
        },
        Err(err) => MaintenanceStep {
            success: false,
            output: format!("{intro}\n{fail_message} ({err})"),
        },
    }
}

pub(crate) fn combine_message(intro: &str, status: &str, output: &std::process::Output) -> String {
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let mut lines = vec![intro.to_string()];
    for text in [stdout.trim(), stderr.trim()] {
        if !text.is_empty() {
            lines.push(text.to_string());
        }
    }
    lines.push(status.to_string());
    lines.join("\n")
}
