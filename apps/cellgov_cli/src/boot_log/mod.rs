//! Keeps the guest's text and the command's own lines of each boot on disk.
//!
//! Each boot gets one folder for its run in the log folder. A log that the
//! host refuses gives a warning, and the boot goes on. The log is host
//! output: nothing reads it back.

mod capped;
mod folder;
#[macro_use]
mod lines;

pub(crate) use lines::{close, copy, err_line, hold, open, out_line, TtyLog};
