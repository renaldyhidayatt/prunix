//! Container tooling detection and storage overview reporting.

use std::env;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::Serialize;

/// Storage overview status for one container tool.
#[derive(Debug, Clone, Serialize)]
pub struct ContainerToolReport {
    /// Whether the tool binary was found on `PATH`.
    pub installed: bool,
    /// Whether the storage query succeeded.
    pub ok: bool,
    /// Command output or an explanatory status message.
    pub output: String,
}

/// Combined Docker and Podman storage report.
#[derive(Debug, Clone, Serialize)]
pub struct ContainerReport {
    /// Docker storage overview.
    pub docker: ContainerToolReport,
    /// Podman storage overview.
    pub podman: ContainerToolReport,
}

/// Inspect Docker and Podman storage using `system df`.
///
/// Missing tools are reported as not installed; daemon failures are captured
/// as human-readable messages instead of aborting the scan.
pub fn report() -> ContainerReport {
    ContainerReport {
        docker: inspect_tool(
            "docker",
            "Docker",
            "Docker daemon unavailable or permission denied.",
        ),
        podman: inspect_tool("podman", "Podman", "Podman storage unavailable."),
    }
}

fn inspect_tool(program: &str, label: &str, unavailable: &str) -> ContainerToolReport {
    if !command_exists(program) {
        return ContainerToolReport {
            installed: false,
            ok: false,
            output: format!("{label} not installed."),
        };
    }

    match Command::new(program).args(["system", "df"]).output() {
        Ok(output) if output.status.success() => {
            let mut text = String::from_utf8_lossy(&output.stdout).trim().to_string();
            if text.is_empty() {
                text = String::from_utf8_lossy(&output.stderr).trim().to_string();
            }
            ContainerToolReport {
                installed: true,
                ok: true,
                output: text,
            }
        }
        Ok(output) => {
            let mut message = unavailable.to_string();
            let stderr = String::from_utf8_lossy(&output.stderr);
            if !stderr.trim().is_empty() {
                message.push_str(": ");
                message.push_str(stderr.trim());
            }
            ContainerToolReport {
                installed: true,
                ok: false,
                output: message,
            }
        }
        Err(err) => ContainerToolReport {
            installed: true,
            ok: false,
            output: format!("{unavailable} ({err})"),
        },
    }
}

/// Return `true` when `name` resolves to an executable file.
///
/// Relative or absolute paths containing `/` are checked directly; bare names
/// are searched on `PATH` without invoking a shell.
pub fn command_exists(name: &str) -> bool {
    if name.contains('/') {
        return is_executable(Path::new(name));
    }

    let Some(path) = env::var_os("PATH") else {
        return false;
    };
    env::split_paths(&path).any(|dir| is_executable(&dir.join(name)))
}

fn is_executable(path: &Path) -> bool {
    let meta = match fs::metadata(path) {
        Ok(meta) => meta,
        Err(_) => return false,
    };
    meta.is_file() && (meta.permissions().mode() & 0o111) != 0
}

/// Resolve an executable to a concrete path on `PATH`, if present.
pub fn resolve_command(name: &str) -> Option<PathBuf> {
    if name.contains('/') {
        let path = PathBuf::from(name);
        return is_executable(&path).then_some(path);
    }
    let path = env::var_os("PATH")?;
    env::split_paths(&path)
        .map(|dir| dir.join(name))
        .find(|candidate| is_executable(candidate))
}
