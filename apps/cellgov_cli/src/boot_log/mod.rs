//! The command's side of the log of a boot. `cellgov_log` has the form of the
//! log and its files.
//!
//! The terminal shows a message as it is. The copy in the log hides the
//! directories of the host, the name of the user and the identity of a console.

// The macros of this module reach only the modules after it.
#[macro_use]
mod terminal;

mod process;
mod users;

pub(crate) use cellgov_log::{
    close, copy, copy_end, stopped, CloseOnPanic, Level, Mask, Stop, Subject, TtyLog, GZIP,
};
pub(crate) use process::{hold, mask_of_process, open, share};
pub(crate) use terminal::{
    err_block, err_line, err_line_as, out_block, out_end, out_line, show_recent_calls, warn_line,
};
