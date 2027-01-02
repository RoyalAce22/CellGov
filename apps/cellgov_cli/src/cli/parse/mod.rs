//! The root of the `cellgov` command tree, its global flags, and the parse of an argv.

mod entry;
mod globals;
mod tree;
pub(crate) mod value;

pub(crate) use entry::{die_usage, parse_or_exit};
#[cfg(test)]
pub(crate) use entry::{parse_with_path, try_parse};
#[cfg(test)]
pub(crate) use globals::{global_refusal, GlobalRefusal};
pub(crate) use globals::{GlobalsRead, Reads, ReadsGlobals};
pub(crate) use tree::{Cli, Globals, OutputFormat};

#[cfg(test)]
#[path = "tests/parse_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/explore_globals_tests.rs"]
mod explore_globals_tests;
