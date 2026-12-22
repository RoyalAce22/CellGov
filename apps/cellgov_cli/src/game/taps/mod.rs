//! Reads debug watch settings and creates captures for `boot run`.
//! `cellgov_boot::taps` owns the watches and capture formats.

mod bundle;
mod error;
mod parse;
mod specs;

pub(crate) use bundle::{from_env, set_watch_vars};
