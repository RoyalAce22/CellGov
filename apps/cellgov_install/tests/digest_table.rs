//! Ungated tests for the shared digest and dump helpers.
//!
//! The parity suites require operator-owned data. This target checks the
//! committed digest tables and dump-root rules on a fresh checkout.

#[path = "digest_table/digests.rs"]
mod digests;
#[path = "digest_table/dumps.rs"]
mod dumps;
#[path = "digest_table/title_digests.rs"]
mod title_digests;
