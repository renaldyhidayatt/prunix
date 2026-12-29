//! Low-level path containment and Linux mount-point detection helpers.

use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::Path;

/// Returns `true` when `path` is contained by `base` using component-wise
/// comparison. Equality is not considered "within".
pub fn is_within(path: &Path, base: &Path) -> bool {
    path != base && path.starts_with(base)
}

/// Best-effort Linux mount point detection.
///
/// Checks `/proc/self/mountinfo` (including bind mounts) and falls back to
/// comparing the device id with the parent directory.
pub fn is_mount_point(path: &Path) -> bool {
    if path == Path::new("/") {
        return true;
    }

    if let Ok(mountinfo) = fs::read_to_string("/proc/self/mountinfo") {
        for line in mountinfo.lines() {
            // mountinfo fields: id parent major:minor root mountpoint ...
            if let Some(field) = line.split_whitespace().nth(4) {
                let decoded = unescape_mountinfo(field);
                if Path::new(&decoded) == path {
                    return true;
                }
            }
        }
    }

    let Ok(metadata) = fs::metadata(path) else {
        return false;
    };
    let Some(parent) = path.parent() else {
        return false;
    };
    match fs::metadata(parent) {
        Ok(parent_metadata) => parent_metadata.dev() != metadata.dev(),
        Err(_) => false,
    }
}

fn unescape_mountinfo(field: &str) -> String {
    let bytes = field.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\\'
            && i + 3 < bytes.len()
            && bytes[i + 1..i + 4]
                .iter()
                .all(|byte| (b'0'..=b'7').contains(byte))
        {
            let value =
                (bytes[i + 1] - b'0') * 64 + (bytes[i + 2] - b'0') * 8 + (bytes[i + 3] - b'0');
            out.push(value);
            i += 4;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}
