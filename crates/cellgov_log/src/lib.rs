//! The form and the words of CellGov's logs, and the log files of a run.
//!
//! Each boot gets one folder for its run in the log folder:
//!
//! - [`KERNEL_FILE`] and [`GAME_FILE`] have the exact bytes that the guest
//!   prints;
//! - [`LOG_FILE`] has the messages of CellGov, down to one [`Level`];
//! - [`TIMELINE_FILE`] has all three in one order;
//! - [`MEMORY_FILE`] has each message with a dump of guest memory.
//!
//! A log that the host refuses gives a warning, and the boot goes on. The log is
//! host output: no boot depends on what a log says. The crate also compresses the
//! logs of old runs and bundles the logs of a run for another person.
//!
//! [`Mask`] hides the directories of the host and the name of the user in the
//! JSON documents of a command. No log uses it.
//!
//! The crate writes files, so it is above the host line and no runtime crate
//! depends on it. It opens no terminal: the caller of [`hold`] gives the
//! function that shows a warning about the log.
//!
//! `docs/reference/boot_log.md` describes the logs for a reader.

#![cfg_attr(test, allow(clippy::unwrap_used))]

mod capped;
mod compress;
pub mod date;
mod dump;
mod ending;
mod files;
mod folder;
mod folders;
mod gap;
mod guest_call;
mod guest_text;
mod head;
mod lines;
mod mask;
mod message;
mod names;
mod recent;
mod record;
pub mod redact;
mod share;

pub use cellgov_diag::Level;
pub use dump::{memory_dump, without_marks};
pub use ending::{close, interrupted, panicked, CloseOnPanic, Stop};
pub use folder::{GAME_FILE, GZIP, KERNEL_FILE, LATEST_FILE, LOG_FILE, MEMORY_FILE, TIMELINE_FILE};
pub use gap::{gap_line, gap_text, stop_line, StopReason};
pub use guest_call::{
    args_text, call_name, call_source, is_exit, pc_text, result_text, thread_text,
};
pub use guest_text::{push_rendered, TextSource};
pub use head::{Build, Subject};
pub use lines::{
    copy, copy_block, copy_end, hold, open, stopped, GuestLog, Program, DEFAULT_LEVEL,
};
pub use mask::Mask;
pub use message::message;
pub use names::{CellError, Hypercall, SystemCall};
pub use recent::{recent_calls, CallEnd, RecentCall, RecentCalls, RECENT_CALLS, RECENT_PCS};
pub use share::{share, Bundle, ShareError};
