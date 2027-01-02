//! `cellgov self decrypt`.

mod command;
#[cfg(feature = "decrypt")]
mod rap;

pub(super) use command::{run, DecryptArgs, EXAMPLES};
