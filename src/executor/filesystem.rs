//! Descriptor-relative, no-symlink-follow recursive directory deletion.

use std::ffi::{CStr, CString, OsStr};
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::io::RawFd;
use std::path::{Path, PathBuf};

use crate::safety::FileIdentity;

/// Errors that can occur during descriptor-relative recursive deletion.
#[derive(Debug, thiserror::Error)]
pub enum DeleteError {
    /// The path has no usable parent directory or file name.
    #[error("path tidak memiliki parent/nama: {0}")]
    InvalidPath(PathBuf),
    /// The path contains an interior NUL byte.
    #[error("path mengandung byte NUL: {0}")]
    InteriorNul(PathBuf),
    /// The directory was replaced or its identity changed mid-deletion.
    #[error("identitas file berubah sebelum dihapus: {0}")]
    IdentityChanged(PathBuf),
    /// A child directory resides on a different filesystem.
    #[error("menolak melewati batas filesystem di {0}")]
    FilesystemBoundary(PathBuf),
    /// An underlying filesystem operation failed.
    #[error("gagal menghapus {path}: {source}")]
    Io {
        /// Path being removed when the error occurred.
        path: PathBuf,
        /// Underlying I/O error.
        #[source]
        source: io::Error,
    },
}

struct OwnedFd(RawFd);

impl OwnedFd {
    fn new(fd: RawFd) -> Self {
        Self(fd)
    }

    fn raw(&self) -> RawFd {
        self.0
    }
}

impl Drop for OwnedFd {
    fn drop(&mut self) {
        if self.0 >= 0 {
            unsafe {
                libc::close(self.0);
            }
        }
    }
}

struct DirStream(*mut libc::DIR);

impl Drop for DirStream {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                libc::closedir(self.0);
            }
        }
    }
}

/// Recursively delete a directory without following symlinks and without
/// crossing filesystem boundaries.
///
/// Uses directory file descriptors and `fstatat`/`openat`/`unlinkat` so the
/// path cannot be replaced by a symlink between validation and removal.
///
/// The root directory must match `expected` (`device`, `inode`) before and
/// during removal; every nested directory is also identity-checked.
///
/// # Errors
///
/// Returns [`DeleteError`] if the path is invalid, replaced concurrently, or
/// contains a directory on another filesystem.
pub fn delete_directory(path: &Path, expected: FileIdentity) -> Result<(), DeleteError> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .ok_or_else(|| DeleteError::InvalidPath(path.to_path_buf()))?;
    let name = path
        .file_name()
        .ok_or_else(|| DeleteError::InvalidPath(path.to_path_buf()))?;

    let parent_c = to_cstring(parent.as_os_str(), path)?;
    let name_c = to_cstring(name, path)?;

    let parent_fd = open_parent(&parent_c).map_err(|source| DeleteError::Io {
        path: path.to_path_buf(),
        source,
    })?;

    let st = fstatat(parent_fd.raw(), &name_c).map_err(|source| DeleteError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    verify_stat(&st, expected, path)?;

    let dir_fd = open_dir_at(parent_fd.raw(), &name_c).map_err(|source| DeleteError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    let dir_st = fstat(dir_fd.raw()).map_err(|source| DeleteError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    verify_stat(&dir_st, expected, path)?;
    let root_dev = dir_st.st_dev;

    remove_contents(dir_fd.raw(), root_dev, path)?;
    drop(dir_fd);

    // Re-check identity after emptying the directory.
    let st_after = fstatat(parent_fd.raw(), &name_c).map_err(|source| DeleteError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    verify_stat(&st_after, expected, path)?;

    unlinkat(parent_fd.raw(), &name_c, libc::AT_REMOVEDIR).map_err(|source| DeleteError::Io {
        path: path.to_path_buf(),
        source,
    })?;

    Ok(())
}

fn remove_contents(dir_fd: RawFd, root_dev: u64, display: &Path) -> Result<(), DeleteError> {
    let dup_fd = unsafe { libc::dup(dir_fd) };
    if dup_fd < 0 {
        return Err(DeleteError::Io {
            path: display.to_path_buf(),
            source: io::Error::last_os_error(),
        });
    }
    let dirp = unsafe { libc::fdopendir(dup_fd) };
    if dirp.is_null() {
        let source = io::Error::last_os_error();
        unsafe {
            libc::close(dup_fd);
        }
        return Err(DeleteError::Io {
            path: display.to_path_buf(),
            source,
        });
    }
    let stream = DirStream(dirp);

    loop {
        unsafe {
            *libc::__errno_location() = 0;
        }
        let entry = unsafe { libc::readdir(stream.0) };
        if entry.is_null() {
            let errno = unsafe { *libc::__errno_location() };
            if errno == 0 {
                break;
            }
            return Err(DeleteError::Io {
                path: display.to_path_buf(),
                source: io::Error::from_raw_os_error(errno),
            });
        }

        let raw_name = unsafe { CStr::from_ptr((*entry).d_name.as_ptr()) };
        let bytes = raw_name.to_bytes();
        if bytes == b"." || bytes == b".." {
            continue;
        }
        let child_name =
            CString::new(bytes).map_err(|_| DeleteError::InteriorNul(display.to_path_buf()))?;
        let child_display = display.join(OsStr::from_bytes(bytes));

        let child_stat = match fstatat(dir_fd, &child_name) {
            Ok(stat) => stat,
            Err(err) if err.kind() == io::ErrorKind::NotFound => continue,
            Err(source) => {
                return Err(DeleteError::Io {
                    path: child_display,
                    source,
                });
            }
        };

        if (child_stat.st_mode & libc::S_IFMT) == libc::S_IFDIR {
            if child_stat.st_dev != root_dev {
                return Err(DeleteError::FilesystemBoundary(child_display));
            }

            let child_fd = open_dir_at(dir_fd, &child_name).map_err(|source| DeleteError::Io {
                path: child_display.clone(),
                source,
            })?;
            let child_fd_stat = fstat(child_fd.raw()).map_err(|source| DeleteError::Io {
                path: child_display.clone(),
                source,
            })?;

            if child_fd_stat.st_dev != child_stat.st_dev
                || child_fd_stat.st_ino != child_stat.st_ino
            {
                return Err(DeleteError::IdentityChanged(child_display));
            }

            remove_contents(child_fd.raw(), root_dev, &child_display)?;
            drop(child_fd);

            // Verify again before rmdir to narrow the substitution window.
            let recheck = fstatat(dir_fd, &child_name).map_err(|source| DeleteError::Io {
                path: child_display.clone(),
                source,
            })?;
            if recheck.st_dev != child_stat.st_dev || recheck.st_ino != child_stat.st_ino {
                return Err(DeleteError::IdentityChanged(child_display));
            }

            unlinkat(dir_fd, &child_name, libc::AT_REMOVEDIR).map_err(|source| {
                DeleteError::Io {
                    path: child_display,
                    source,
                }
            })?;
        } else {
            unlinkat(dir_fd, &child_name, 0).map_err(|source| DeleteError::Io {
                path: child_display,
                source,
            })?;
        }
    }

    Ok(())
}

fn to_cstring(value: &OsStr, path: &Path) -> Result<CString, DeleteError> {
    CString::new(value.as_bytes()).map_err(|_| DeleteError::InteriorNul(path.to_path_buf()))
}

fn open_parent(parent: &CString) -> io::Result<OwnedFd> {
    let fd = unsafe {
        libc::open(
            parent.as_ptr(),
            libc::O_RDONLY | libc::O_DIRECTORY | libc::O_CLOEXEC | libc::O_NOFOLLOW,
        )
    };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(OwnedFd::new(fd))
}

fn open_dir_at(parent_fd: RawFd, name: &CString) -> io::Result<OwnedFd> {
    let fd = unsafe {
        libc::openat(
            parent_fd,
            name.as_ptr(),
            libc::O_RDONLY | libc::O_DIRECTORY | libc::O_CLOEXEC | libc::O_NOFOLLOW,
        )
    };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(OwnedFd::new(fd))
}

fn fstat(fd: RawFd) -> io::Result<libc::stat> {
    let mut st: libc::stat = unsafe { std::mem::zeroed() };
    let rc = unsafe { libc::fstat(fd, &mut st) };
    if rc == 0 {
        Ok(st)
    } else {
        Err(io::Error::last_os_error())
    }
}

fn fstatat(dir_fd: RawFd, name: &CString) -> io::Result<libc::stat> {
    let mut st: libc::stat = unsafe { std::mem::zeroed() };
    let rc = unsafe { libc::fstatat(dir_fd, name.as_ptr(), &mut st, libc::AT_SYMLINK_NOFOLLOW) };
    if rc == 0 {
        Ok(st)
    } else {
        Err(io::Error::last_os_error())
    }
}

fn verify_stat(st: &libc::stat, expected: FileIdentity, path: &Path) -> Result<(), DeleteError> {
    if (st.st_mode & libc::S_IFMT) != libc::S_IFDIR {
        return Err(DeleteError::IdentityChanged(path.to_path_buf()));
    }
    if st.st_dev != expected.device || st.st_ino != expected.inode {
        return Err(DeleteError::IdentityChanged(path.to_path_buf()));
    }
    Ok(())
}

fn unlinkat(dir_fd: RawFd, name: &CString, flags: libc::c_int) -> io::Result<()> {
    let rc = unsafe { libc::unlinkat(dir_fd, name.as_ptr(), flags) };
    if rc == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}
