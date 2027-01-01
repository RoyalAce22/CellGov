//! What a boot reports, as plain records.
//!
//! A crate below the host line can build an [`Event`], which holds facts and no
//! level. The host puts it in a [`Record`] with a [`Level`]. `cellgov_log`
//! gives a record its text.
//!
//! The crate does no I/O, and no guest-visible behaviour reads a record.
//! `cellgov_trace` has the separate records for replay and comparison.

#![cfg_attr(
    not(test),
    forbid(
        clippy::disallowed_methods,
        clippy::disallowed_macros,
        clippy::print_stdout,
        clippy::print_stderr,
        clippy::dbg_macro
    )
)]

mod event;
mod record;

pub use event::{Event, Field, Value};
pub use record::{Level, Place, Record, Thread};
