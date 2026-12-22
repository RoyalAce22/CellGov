//! Builds one SQLite database from the archives under `docs/reference/`.
//! The `ref_key` table lets callers join rows across archives. Use [`RefDb`]
//! for read-only queries against the local database.

#![cfg_attr(test, allow(clippy::unwrap_used))]

mod browse;
mod builder;
mod error;
mod fresh;
mod keys;
mod query;
mod source;

#[cfg(any(test, feature = "test-support"))]
#[allow(clippy::unwrap_used)]
#[path = "tests/fixture.rs"]
mod fixture;

pub use builder::{build, db_path, DB_FILE, SCHEMA_VERSION};
pub use error::RefDbError;
#[cfg(feature = "test-support")]
pub use fixture::populate_fixture;
pub use fresh::{ensure, staleness, Freshness, Stale};
pub use keys::{KeyKind, KERNEL_BASE};
pub use query::{Cell, QueryResult, RefDb};
