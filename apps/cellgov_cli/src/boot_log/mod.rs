//! Keeps the guest's text and the command's own lines of each boot on disk.
//!
//! Each boot gets one folder for its run in the log folder. A log that the
//! host refuses gives a warning, and the boot goes on. The log is host
//! output: nothing reads it back.
//!
//! The copy of a line hides the directories of the host and the identity of
//! a console. The terminal shows the whole line.

mod capped;
mod folder;
#[macro_use]
mod lines;
mod mask;

pub(crate) use lines::{close, copy, err_line, hold, open, out_line, TtyLog};
