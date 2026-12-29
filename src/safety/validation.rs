//! Candidate inspection and safety policy enforcement.

use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use crate::config::Category;
use crate::safety::path::{is_mount_point, is_within};

/// Filesystem identity `(device, inode)` used to detect path replacement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileIdentity {
    /// Device id (`st_dev`).
    pub device: u64,
    /// Inode number (`st_ino`).
    pub inode: u64,
}

/// Reasons a path can fail safety validation.
#[derive(Debug, thiserror::Error)]
pub enum SafetyError {
    /// The path could not be inspected.
    #[error("path tidak tersedia: {path}: {source}")]
    Unavailable {
        /// Path that could not be inspected.
        path: PathBuf,
        /// Underlying I/O error.
        #[source]
        source: std::io::Error,
    },
    /// The path (or its final component) is a symlink.
    #[error("symlink tidak diizinkan: {0}")]
    SymlinkNotAllowed(PathBuf),
    /// The path exists but is not a directory.
    #[error("bukan direktori: {0}")]
    NotDirectory(PathBuf),
    /// A project candidate lies outside the configured project root.
    #[error("path di luar root proyek: {0}")]
    OutsideProjectRoot(PathBuf),
    /// A language/system candidate lies outside `$HOME`.
    #[error("path di luar home: {0}")]
    OutsideHome(PathBuf),
    /// The supplied category cannot be used for filesystem deletion.
    #[error("kategori tidak valid untuk operasi filesystem: {0}")]
    InvalidCategory(Category),
    /// The path is a mount point.
    #[error("mount point tidak boleh dihapus: {0}")]
    MountPoint(PathBuf),
    /// The path is `/`, `$HOME`, or another overly broad location.
    #[error("path terlalu luas untuk dihapus: {0}")]
    TooBroad(PathBuf),
    /// Canonicalization before deletion no longer matches the scanned path.
    #[error("path berubah setelah scan (indikasi race/substitusi): {0}")]
    PathChanged(PathBuf),
    /// The directory was replaced by a different inode after scanning.
    #[error("identitas file berubah setelah scan: {0}")]
    IdentityChanged(PathBuf),
    /// Canonicalization failed.
    #[error("gagal canonicalize {path}: {source}")]
    Canonicalize {
        /// Path that failed to canonicalize.
        path: PathBuf,
        /// Underlying I/O error.
        #[source]
        source: std::io::Error,
    },
}

/// Immutable safety policy shared by scanner validation and deletion checks.
#[derive(Debug, Clone)]
pub struct SafetyPolicy {
    root: PathBuf,
    home: PathBuf,
}

impl SafetyPolicy {
    /// Create a policy allowing project candidates under `root` and
    /// language/system candidates under `home`.
    pub fn new(root: PathBuf, home: PathBuf) -> Self {
        Self { root, home }
    }

    /// Configured project scan root.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Configured canonical home directory.
    pub fn home(&self) -> &Path {
        &self.home
    }

    /// Validate and canonicalize a directory discovered during scanning.
    ///
    /// Rejects symlinks, non-directories, paths outside their category
    /// boundary, overly broad paths, and mount points. Returns the canonical
    /// path together with the identity that must still match before deletion.
    pub fn validate_scan_candidate(
        &self,
        path: &Path,
        category: Category,
    ) -> Result<(PathBuf, FileIdentity), SafetyError> {
        let (canonical, identity) = inspect_directory(path)?;
        self.check_allowed(&canonical, category)?;
        if is_mount_point(&canonical) {
            return Err(SafetyError::MountPoint(canonical));
        }
        Ok((canonical, identity))
    }

    /// Re-validate a candidate immediately before deletion.
    ///
    /// Guards against symlink substitution, canonical path drift, mount point
    /// changes, and replacement of the directory with a different inode.
    ///
    /// # Errors
    ///
    /// Returns [`SafetyError`] when the path must not be deleted.
    pub fn validate_for_deletion(
        &self,
        path: &Path,
        category: Category,
        expected: FileIdentity,
    ) -> Result<(), SafetyError> {
        let (canonical, current) = inspect_directory(path)?;

        if canonical != path {
            return Err(SafetyError::PathChanged(path.to_path_buf()));
        }

        self.check_allowed(&canonical, category)?;

        if is_mount_point(&canonical) {
            return Err(SafetyError::MountPoint(canonical));
        }

        if current != expected {
            return Err(SafetyError::IdentityChanged(path.to_path_buf()));
        }

        Ok(())
    }

    fn check_allowed(&self, canonical: &Path, category: Category) -> Result<(), SafetyError> {
        if canonical == Path::new("/") || canonical == self.home {
            return Err(SafetyError::TooBroad(canonical.to_path_buf()));
        }

        match category {
            Category::Project => {
                if !is_within(canonical, &self.root) {
                    return Err(SafetyError::OutsideProjectRoot(canonical.to_path_buf()));
                }
            }
            Category::Language | Category::System => {
                if !is_within(canonical, &self.home) {
                    return Err(SafetyError::OutsideHome(canonical.to_path_buf()));
                }
            }
            Category::All | Category::Container => {
                return Err(SafetyError::InvalidCategory(category));
            }
        }

        Ok(())
    }
}

/// Inspect a path without following the final symlink and return its canonical
/// directory path and [`FileIdentity`].
///
/// # Errors
///
/// Returns [`SafetyError`] if the path is unavailable, a symlink, not a
/// directory, or cannot be canonicalized.
pub fn inspect_directory(path: &Path) -> Result<(PathBuf, FileIdentity), SafetyError> {
    let link_meta = fs::symlink_metadata(path).map_err(|source| SafetyError::Unavailable {
        path: path.to_path_buf(),
        source,
    })?;

    if link_meta.file_type().is_symlink() {
        return Err(SafetyError::SymlinkNotAllowed(path.to_path_buf()));
    }
    if !link_meta.is_dir() {
        return Err(SafetyError::NotDirectory(path.to_path_buf()));
    }

    let canonical = fs::canonicalize(path).map_err(|source| SafetyError::Canonicalize {
        path: path.to_path_buf(),
        source,
    })?;
    let canonical_meta =
        fs::symlink_metadata(&canonical).map_err(|source| SafetyError::Unavailable {
            path: canonical.clone(),
            source,
        })?;

    if canonical_meta.file_type().is_symlink() {
        return Err(SafetyError::SymlinkNotAllowed(canonical));
    }
    if !canonical_meta.is_dir() {
        return Err(SafetyError::NotDirectory(canonical));
    }

    let identity = FileIdentity {
        device: canonical_meta.dev(),
        inode: canonical_meta.ino(),
    };

    Ok((canonical, identity))
}
