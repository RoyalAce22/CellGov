//! The schema vocabulary and the specs of the shared firmware tables.

mod firmware;
mod schema;

pub use firmware::*;
pub use schema::*;

#[cfg(test)]
#[path = "tests/spec_tests.rs"]
mod tests;
