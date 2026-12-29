//! Path safety primitives and pre-deletion validation.
//!
//! Shared by the scanner (to reject unsafe candidates early) and the executor
//! (to re-check immediately before deletion).

pub mod path;
pub mod validation;

pub use path::is_mount_point;
pub use validation::{FileIdentity, SafetyError, SafetyPolicy};
