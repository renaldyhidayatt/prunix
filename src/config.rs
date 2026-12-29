//! Validated runtime configuration and category definitions.

use std::env;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use clap::ValueEnum;
use serde::Serialize;

use crate::cli::Cli;

/// Maximum accepted value for `--min-size` (in MB).
pub const MAX_MIN_SIZE_MB: u64 = 1_048_576;
/// Maximum accepted value for `--limit`.
pub const MAX_LIMIT: usize = 1_000_000;

/// Cleaning category selected by the user.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Category {
    /// All categories.
    All,
    /// Build artifacts and generated project directories.
    Project,
    /// Global language and package-manager caches.
    Language,
    /// User-level system caches.
    System,
    /// Docker and Podman storage.
    Container,
}

impl Category {
    /// Returns `true` when project artifacts should be scanned.
    pub fn includes_project(self) -> bool {
        matches!(self, Self::All | Self::Project)
    }

    /// Returns `true` when language caches should be scanned.
    pub fn includes_language(self) -> bool {
        matches!(self, Self::All | Self::Language)
    }

    /// Returns `true` when user system caches should be scanned.
    pub fn includes_system(self) -> bool {
        matches!(self, Self::All | Self::System)
    }

    /// Returns `true` when container storage should be inspected or cleaned.
    pub fn includes_container(self) -> bool {
        matches!(self, Self::All | Self::Container)
    }
}

impl fmt::Display for Category {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            Self::All => "all",
            Self::Project => "project",
            Self::Language => "language",
            Self::System => "system",
            Self::Container => "container",
        };
        f.write_str(name)
    }
}

/// Errors produced while validating CLI configuration.
#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    /// The root path argument was empty.
    #[error("root kosong")]
    EmptyRoot,
    /// The configured scan root does not exist.
    #[error("root tidak ditemukan: {0}")]
    RootNotFound(PathBuf),
    /// The configured scan root is not a directory.
    #[error("root bukan direktori: {0}")]
    RootNotDirectory(PathBuf),
    /// The configured scan root is itself a symlink.
    #[error("root tidak boleh berupa symlink: {0}")]
    RootIsSymlink(PathBuf),
    /// The scan root is `/` or the user's home directory.
    #[error("root terlalu luas atau tidak aman: {0}")]
    RootTooBroad(PathBuf),
    /// `$HOME` is missing, unreadable, or not a directory.
    #[error("HOME tidak ditemukan atau tidak valid")]
    InvalidHome,
    /// `--min-size` exceeds [`MAX_MIN_SIZE_MB`].
    #[error("--min-size terlalu besar (maksimum {MAX_MIN_SIZE_MB} MB)")]
    MinSizeTooLarge,
    /// `--limit` exceeds [`MAX_LIMIT`].
    #[error("--limit terlalu besar (maksimum {MAX_LIMIT})")]
    LimitTooLarge,
    /// `--yes` was supplied without `--execute`.
    #[error("--yes membutuhkan --execute")]
    YesWithoutExecute,
    /// The scan root could not be accessed while validating it.
    #[error("gagal mengakses root {path}: {source}")]
    RootIo {
        /// Path that failed to resolve.
        path: PathBuf,
        /// Underlying I/O error.
        #[source]
        source: std::io::Error,
    },
}

/// Fully validated runtime configuration derived from CLI arguments.
#[derive(Debug, Clone)]
pub struct Config {
    /// Canonical absolute project scan root.
    pub root: PathBuf,
    /// Canonical absolute home directory.
    pub home: PathBuf,
    /// Selected cleaning category.
    pub category: Category,
    /// Minimum candidate size in megabytes.
    pub min_size_mb: u64,
    /// Maximum number of eligible candidates (`0` means unlimited).
    pub limit: usize,
    /// Whether deletion and maintenance are enabled.
    pub execute: bool,
    /// Whether confirmation prompts are skipped.
    pub assume_yes: bool,
    /// Whether output should be structured JSON.
    pub json: bool,
}

impl Config {
    /// Validate CLI arguments and environment into a [`Config`].
    ///
    /// Rejects empty roots, symlink roots, `/` or `$HOME` as roots, invalid
    /// limits, and `--yes` without `--execute`.
    pub fn from_cli(cli: Cli) -> Result<Self, ConfigError> {
        let home = resolve_home()?;

        let root_input = cli
            .root
            .or_else(|| env::var_os("TARGET_CLEAN_ROOT").map(PathBuf::from))
            .unwrap_or_else(|| home.join("Projects"));

        if root_input.as_os_str().is_empty() {
            return Err(ConfigError::EmptyRoot);
        }

        let root = validate_root(&root_input, &home)?;
        let execute = cli.execute && !cli.dry_run;

        if cli.min_size > MAX_MIN_SIZE_MB {
            return Err(ConfigError::MinSizeTooLarge);
        }
        if cli.limit > MAX_LIMIT {
            return Err(ConfigError::LimitTooLarge);
        }
        if cli.yes && !execute {
            return Err(ConfigError::YesWithoutExecute);
        }

        Ok(Self {
            root,
            home,
            category: cli.category,
            min_size_mb: cli.min_size,
            limit: cli.limit,
            execute,
            assume_yes: cli.yes,
            json: cli.json,
        })
    }
}

fn resolve_home() -> Result<PathBuf, ConfigError> {
    let raw = env::var_os("HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .ok_or(ConfigError::InvalidHome)?;
    let canonical = fs::canonicalize(&raw).map_err(|_| ConfigError::InvalidHome)?;
    let meta = fs::metadata(&canonical).map_err(|_| ConfigError::InvalidHome)?;
    if !meta.is_dir() {
        return Err(ConfigError::InvalidHome);
    }
    Ok(canonical)
}

fn validate_root(input: &Path, home: &Path) -> Result<PathBuf, ConfigError> {
    let meta = fs::symlink_metadata(input).map_err(|source| {
        if source.kind() == std::io::ErrorKind::NotFound {
            ConfigError::RootNotFound(input.to_path_buf())
        } else {
            ConfigError::RootIo {
                path: input.to_path_buf(),
                source,
            }
        }
    })?;

    if meta.file_type().is_symlink() {
        return Err(ConfigError::RootIsSymlink(input.to_path_buf()));
    }
    if !meta.is_dir() {
        return Err(ConfigError::RootNotDirectory(input.to_path_buf()));
    }

    let canonical = fs::canonicalize(input).map_err(|source| ConfigError::RootIo {
        path: input.to_path_buf(),
        source,
    })?;

    if canonical == Path::new("/") || canonical == home {
        return Err(ConfigError::RootTooBroad(canonical));
    }

    Ok(canonical)
}
