//! Normalized observations, run identities, microtest manifests, and console captures.
//! Tools that only read and write these records can use this crate without linking the runtime.

#![cfg_attr(test, allow(clippy::unwrap_used))]

pub mod console_profile;
pub mod frame;
pub mod hardware_capture;
pub mod identity;
pub mod manifest;
pub use cellgov_micro_suite as micro_suite;
pub mod observation;

#[cfg(test)]
#[path = "tests/test_support.rs"]
mod test_support;
