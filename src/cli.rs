//! Command-line argument definitions and interactive selection parsing.

use std::path::PathBuf;

use clap::Parser;

use crate::config::Category;

/// Linux development cleaner. Dry-run is the default; deletion requires
/// `--execute` and explicit confirmation.
#[derive(Debug, Clone, Parser)]
#[command(
    name = "prunix",
    version,
    about = "Linux development cleaner (dry-run by default)",
    long_about = None,
    after_help = "Safety:\n  - Dry-run is the default.\n  - No automatic deletion of Docker/Podman volumes.\n  - No automatic deletion of source dependencies.\n  - No automatic deletion of VM disks or databases.\n  - Symlinks and mount points are rejected."
)]
pub struct Cli {
    /// Project scan root. Defaults to `$TARGET_CLEAN_ROOT` or `$HOME/Projects`.
    #[arg(short = 'r', long, value_name = "DIR")]
    pub root: Option<PathBuf>,

    /// Category to scan and clean
    #[arg(short = 'c', long, value_enum, default_value_t = Category::All)]
    pub category: Category,

    /// Minimum candidate size in MB
    #[arg(short = 'm', long, value_name = "MB", default_value_t = 0)]
    pub min_size: u64,

    /// Limit eligible candidates (0 = all)
    #[arg(short = 'l', long, value_name = "N", default_value_t = 0)]
    pub limit: usize,

    /// Scan only; never delete (default)
    #[arg(short = 'n', long, conflicts_with = "execute")]
    pub dry_run: bool,

    /// Enable cleanup after explicit confirmation
    #[arg(short = 'e', long)]
    pub execute: bool,

    /// Execute without confirmation (requires --execute)
    #[arg(short = 'y', long)]
    pub yes: bool,

    /// Print a structured JSON scan report instead of the table
    #[arg(long)]
    pub json: bool,
}

/// Parse an interactive selection like `all`, `1-5,8` or `1`.
///
/// Returns `Ok(None)` for cancellation, `Ok(Some(indices))` with zero-based
/// candidate indices, or `Err` for malformed/out-of-range input.
pub fn parse_selection(answer: &str, count: usize) -> Result<Option<Vec<usize>>, String> {
    let answer = answer.trim().to_ascii_lowercase();
    match answer.as_str() {
        "all" | "a" | "yes" | "y" | "semua" => {
            return Ok(Some((0..count).collect()));
        }
        "" | "n" | "no" | "batal" => return Ok(None),
        _ => {}
    }

    let mut selected = Vec::new();
    let mut seen = std::collections::HashSet::new();

    for part in answer.split(',') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }

        if let Some((lo, hi)) = part.split_once('-') {
            if hi.contains('-') || lo.is_empty() || hi.is_empty() {
                return Err(format!("format pilihan tidak dikenal: {part}"));
            }
            let lo: usize = lo
                .parse()
                .map_err(|_| format!("format pilihan tidak dikenal: {part}"))?;
            let hi: usize = hi
                .parse()
                .map_err(|_| format!("format pilihan tidak dikenal: {part}"))?;
            if lo < 1 || hi > count || lo > hi {
                return Err(format!("rentang tidak valid: {part}"));
            }
            for n in lo..=hi {
                let index = n - 1;
                if seen.insert(index) {
                    selected.push(index);
                }
            }
        } else {
            let n: usize = part
                .parse()
                .map_err(|_| format!("format pilihan tidak dikenal: {part}"))?;
            if n < 1 || n > count {
                return Err(format!("nomor tidak valid: {part}"));
            }
            let index = n - 1;
            if seen.insert(index) {
                selected.push(index);
            }
        }
    }

    if selected.is_empty() {
        Ok(None)
    } else {
        Ok(Some(selected))
    }
}

#[cfg(test)]
mod tests {
    use super::parse_selection;

    #[test]
    fn parses_selectors() {
        assert_eq!(parse_selection("all", 3).unwrap(), Some(vec![0, 1, 2]));
        assert_eq!(parse_selection("1-3,8", 8).unwrap(), Some(vec![0, 1, 2, 7]));
        assert_eq!(parse_selection(" 2 , 2, 1 ", 3).unwrap(), Some(vec![1, 0]));
        assert_eq!(parse_selection("", 3).unwrap(), None);
        assert_eq!(parse_selection("batal", 3).unwrap(), None);
        assert!(parse_selection("0", 3).is_err());
        assert!(parse_selection("4", 3).is_err());
        assert!(parse_selection("3-2", 3).is_err());
        assert!(parse_selection("abc", 3).is_err());
    }
}
