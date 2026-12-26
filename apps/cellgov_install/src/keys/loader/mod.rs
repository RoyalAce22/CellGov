//! Reads key files and assembles their keysets.

mod builder;
mod parse;
mod text;
mod walk;

pub(super) use builder::{Loader, PendingHalf};
pub(super) use text::{decode_named_hex, length_only, redacted_label, redacted_name};

#[cfg(test)]
#[path = "tests/loader_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/constructor_catalog_tests.rs"]
mod constructor_catalog_tests;
