//! The table list: each facts table's name, owner class, columns and key.

mod registry;
mod schema;
mod tables;

pub use registry::*;
pub use schema::*;
pub use tables::*;

#[cfg(test)]
#[path = "tests/spec_tests.rs"]
mod tests;
