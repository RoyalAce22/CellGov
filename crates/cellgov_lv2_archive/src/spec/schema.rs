//! The archive's regenerate command, gate, schema version and shared foreign key.

use cellgov_archive::{Column, ColumnKind};

/// The command that rewrites every generated file of the archive.
pub const REGENERATE: &str = "CELLGOV_REGENERATE=1 cargo test -p cellgov_lv2_archive --test lv2_archive committed_archive_matches_generator";

/// The test that fails when a committed generated file is stale.
pub const GATE: &str = "committed_archive_matches_generator";

/// Pins SQLite's `user_version` to the archive's frozen schema.
pub const SCHEMA_VERSION: u32 = 11;

/// The `ordinal` column that references the `route` table.
pub const ORDINAL_ROUTE_FK: Column =
    Column::req("ordinal", ColumnKind::Integer).refs("route", "ordinal");
