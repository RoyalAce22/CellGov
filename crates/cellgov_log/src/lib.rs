//! The form and the words of CellGov's logs, and the log files of a run.
//!
//! Each boot gets one folder for its run in the log folder. A log that the
//! host refuses gives a warning, and the boot goes on. The log is host
//! output: no boot depends on what a log says. The crate also compresses the
//! logs of old runs and makes the shared copy of a run.
//!
//! [`message()`] gives the text of an event of `cellgov_diag`, and [`gap_line`]
//! and [`stop_line`] the text of a gap and of a stop.
//! The copy of a message starts with its time and its [`Level`]. It hides the
//! directories of the host, the name of the user and the identity of a console.
//!
//! [`CellError`], [`SystemCall`] and [`Hypercall`] show a number with its name.
//!
//! The crate writes files, so it is above the host line and no runtime crate
//! depends on it. It opens no terminal: the caller of [`hold`] gives the
//! function that shows a warning about the log.
//!
//! `docs/reference/boot_log.md` describes the logs for a reader.

#![cfg_attr(test, allow(clippy::unwrap_used))]

mod capped;
mod clean;
mod compress;
pub mod date;
mod ending;
mod folder;
mod gap;
mod guest_call;
mod head;
mod lines;
mod mask;
mod message;
mod names;
mod recent;
mod record;
pub mod redact;
mod share;
pub mod shown_bytes;

pub use cellgov_diag::Level;
pub use ending::{close, interrupted, panicked, CloseOnPanic, Stop};
pub use folder::{DEBUG_FILE, GZIP, LATEST_FILE, REPORT_FILE, TTY_FILE};
pub use gap::{gap_line, gap_text, stop_line, StopReason};
pub use guest_call::{
    args_text, call_name, call_source, is_exit, pc_text, result_text, thread_text,
};
pub use head::{Build, Subject};
pub use lines::{copy, copy_block, copy_end, hold, open, stopped, Program, TtyLog};
pub use mask::{CommandLine, Mask};
pub use message::message;
pub use names::{CellError, Hypercall, SystemCall};
pub use recent::{recent_calls, CallEnd, RecentCall, RecentCalls, RECENT_CALLS, RECENT_PCS};
pub use share::{share, ShareError, SharedCopy};
pub use shown_bytes::{guest_bytes, message_parts, without_marks, MessagePart};
