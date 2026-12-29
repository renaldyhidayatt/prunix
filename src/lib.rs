//! # prunix
//!
//! A safety-focused Linux development cleaner written in Rust.
//!
//! `prunix` scans common build artifacts, package-manager caches, user system
//! caches, and container storage. The default mode is a **dry run**: nothing
//! is deleted unless [`config::Config::execute`] is enabled through the CLI
//! flag `--execute` and the user explicitly approves deletion.
//!
//! ## Architecture
//!
//! The crate is split into small modules with clear authority boundaries:
//!
//! - [`scanner`] discovers candidate directories. It is strictly read-only.
//! - [`analyzer`] measures candidate sizes and applies size filtering.
//! - [`safety`] validates canonical paths, symlinks, mount points, and file
//!   identities before deletion.
//! - [`executor`] is the only module allowed to delete filesystem entries.
//! - [`output`] renders tables, JSON reports, and execution summaries.
//! - [`cli`] and [`config`] parse and validate command-line configuration.
//!
//! ## Example
//!
//! ```no_run
//! use prunix::config::Category;
//! use prunix::safety::SafetyPolicy;
//! use std::path::PathBuf;
//!
//! let policy = SafetyPolicy::new(PathBuf::from("/tmp/projects"), PathBuf::from("/home/user"));
//! let (canonical, identity) = policy
//!     .validate_scan_candidate(std::path::Path::new("/tmp/projects/app/target"), Category::Project)
//!     .expect("safe project artifact");
//! assert!(canonical.starts_with("/tmp/projects"));
//! let _ = identity;
//! ```
//!
//! ## Safety guarantees
//!
//! - Symlink candidates are rejected and traversal never follows symlinks.
//! - Paths are canonicalized and re-checked before deletion to detect
//!   substitution.
//! - Mount points are rejected.
//! - File identity `(device, inode)` is verified before removal.
//! - Recursive deletion uses descriptor-relative syscalls and never crosses
//!   filesystem boundaries.
//! - No shell is used for filesystem operations.

#![warn(missing_docs)]

pub mod analyzer;
pub mod cli;
pub mod config;
pub mod executor;
pub mod output;
pub mod safety;
pub mod scanner;
