//! Generates the title index, firmware table, and per-title grids.
//! [`run()`] removes orphaned title pages. The drift gate compares the complete generated file set.

mod cell;
mod detail;
mod firmware;
mod index;
mod load;
mod run;

#[cfg(test)]
#[path = "tests/test_fixtures.rs"]
mod test_fixtures;

pub(crate) use run::run;
