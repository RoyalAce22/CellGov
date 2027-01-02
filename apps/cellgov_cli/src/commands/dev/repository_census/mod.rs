//! `cellgov dev repository-census`: boots an LV2 kernel, logs its repository
//! reads, and reports how the boot ran.

mod command;
mod report;

#[cfg(test)]
pub(crate) use command::open_guest_output;
pub(super) use command::{run, RepositoryCensusArgs, EXAMPLES};
