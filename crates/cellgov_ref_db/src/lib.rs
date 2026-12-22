//! The shared reference database: one SQLite file built from the three
//! public text sources under `docs/reference/`, and read-only queries
//! on it.
//!
//! The sources are the LV1 census (`lv1/`), the LV2 census (`lv2/`)
//! and the facts (`facts/`). Each source keeps its own tables under the
//! names its `sql/schema.sql` gives. The firmware and PUP tables that
//! the LV1 and facts sources borrow are built once, from the LV2 files.
//! The `ref_key` table holds the keys that join rows across the sources.
//!
//! The build reads the sources and never writes them. The database is a
//! build output: [`ensure`] rebuilds it when it is missing or stale.
//! Only `cellgov_cli` depends on this crate, and no runtime crate links
//! SQLite.

#![cfg_attr(test, allow(clippy::unwrap_used))]

mod builder;
mod error;
mod fresh;
mod keys;
mod query;
mod source;

#[cfg(test)]
#[path = "tests/fixture.rs"]
mod fixture;

pub use builder::{build, db_path, DB_FILE, SCHEMA_VERSION};
pub use error::RefDbError;
pub use fresh::{ensure, staleness, Freshness, Stale};
pub use keys::{KeyKind, KERNEL_BASE};
pub use query::{Cell, QueryResult, RefDb};
