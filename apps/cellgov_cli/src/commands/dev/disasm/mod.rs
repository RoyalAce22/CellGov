//! Runs PowerPC disassembly over a guest address range without booting the title.
//! See [`stream`] for the stdout and stderr contract.

mod alignment;
mod command;
mod stream;

#[cfg(test)]
#[path = "tests/test_support.rs"]
mod test_support;

pub(super) use command::{run, DisasmArgs, EXAMPLES};
