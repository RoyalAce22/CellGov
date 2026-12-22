//! Defines the regeneration command, validation gates and schema version for the facts archive.

/// The command that rewrites every generated file of the archive.
pub const REGENERATE: &str = "CELLGOV_REGENERATE=1 cargo test -p cellgov_facts_archive --test facts_archive committed_archive_matches_generator";

/// The test that fails when a committed generated file is stale.
pub const GATE: &str = "committed_archive_matches_generator";

/// The test that fails when a committed table breaks a row rule.
pub const ROW_GATE: &str = "committed_tables_keep_the_row_rules";

/// Pins SQLite's `user_version` to the archive's frozen schema.
pub const SCHEMA_VERSION: u32 = 1;
