//! `cellgov dev titles-gen` generates the title and firmware reference
//! documents. [`run()`] removes orphaned title pages.

mod cell;
mod detail;
mod firmware;
mod index;
mod load;
mod run;

#[cfg(test)]
#[path = "tests/test_fixtures.rs"]
mod test_fixtures;

pub(crate) use run::{run, TitlesGenArgs, EXAMPLES};
