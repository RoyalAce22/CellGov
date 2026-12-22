//! Runs PowerPC disassembly over a guest address range without booting the title.
//! See [`stream`] for the stdout and stderr contract.

mod args;
mod entry;
mod stream;

#[cfg(test)]
#[path = "tests/test_support.rs"]
mod test_support;

pub(crate) use entry::run;
