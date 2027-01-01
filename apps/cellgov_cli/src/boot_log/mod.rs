//! The command's side of the log of a boot. `cellgov_log` has the form of the
//! log and its files.

// The macros of this module reach only the modules after it.
#[macro_use]
mod terminal;

mod process;

pub(crate) use cellgov_log::{
    close, copy, copy_end, share, stopped, CloseOnPanic, GuestLog, Level, Mask, Stop, Subject,
};
pub(crate) use process::{hold, mask_of_process, open};
pub(crate) use terminal::{
    err_block, err_line, out_block, out_end, out_line, show_block, show_line, show_recent_calls,
    warn_line,
};
