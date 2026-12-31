//! Keeps the guest's text and the command's own lines of each boot on disk.
//!
//! Each boot gets one folder for its run in the log folder. A log that the
//! host refuses gives a warning, and the boot goes on. The log is host
//! output: no boot depends on what a log says. The module also compresses the
//! logs of old runs and makes the shared copy of a run.
//!
//! The copy of a message starts with its time and its [`Level`]. It hides the
//! directories of the host, the name of the user and the identity of a console.
//! The terminal shows the message as it is.

mod capped;
mod clean;
mod compress;
mod ending;
mod folder;
mod head;
#[macro_use]
mod lines;
mod mask;
mod record;
mod share;

pub(crate) use ending::{close, CloseOnPanic, Stop};
pub(crate) use folder::GZIP;
pub(crate) use head::Subject;
pub(crate) use lines::{
    copy, err_block, err_line, err_line_as, hold, open, out_block, out_line, stopped, warn_line,
    TtyLog,
};
pub(crate) use mask::Mask;
pub(crate) use record::Level;
pub(crate) use share::share;
