//! The exit statuses that several `diff` verbs give.

use crate::cli::exit_codes;

/// Exit code: a state or zoom trace failed to decode, so no verdict
/// covers the records past the cut.
pub(super) const EXIT_CORRUPT_TRACE: i32 = exit_codes::command_specific(31);

/// Exit code: the two sides hold state hashes of two schemes, so the
/// comparison skips the hashes.
pub(super) const EXIT_SCHEME_MISMATCH: i32 = exit_codes::command_specific(32);
