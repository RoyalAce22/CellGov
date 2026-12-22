//! Scratch directories for install tests, where a leaked tree can cost gigabytes.

// Each integration test binary compiles this module separately, and
// some do not use a scratch directory. An unused re-export warns under
// `unused_imports`.
#![allow(dead_code, unused_imports)]

pub use cellgov_testkit::scratch::scratch_labeled;
