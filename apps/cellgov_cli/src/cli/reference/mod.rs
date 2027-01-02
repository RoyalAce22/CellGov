//! The command tree as help text and as the `docs/cli/` pages.
//!
//! One decorated [`clap::Command`] answers both surfaces.

mod examples;
mod render;
mod schema;
mod tree;

#[cfg(test)]
mod normalize;

pub(crate) use examples::Examples;
pub(crate) use render::{carries_footer, render_pages, Page};
pub(crate) use tree::command_tree;

#[cfg(test)]
#[path = "tests/examples_tests.rs"]
mod examples_tests;

#[cfg(test)]
#[path = "tests/schema_tests.rs"]
mod schema_tests;

#[cfg(test)]
#[path = "tests/schema_layout_tests.rs"]
mod schema_layout_tests;

#[cfg(test)]
#[path = "tests/drift_tests.rs"]
mod drift_tests;
