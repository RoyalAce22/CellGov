//! Parses and renders the LV1 archive of hypercall sites and repository reads.
//! The `lv1_archive` integration test checks the generated files and rewrites
//! them under `CELLGOV_REGENERATE=1`.
//!
//! Nothing here opens a file, and the runtime never calls this crate.

#![cfg_attr(test, allow(clippy::unwrap_used))]
#![cfg_attr(
    not(test),
    forbid(
        clippy::disallowed_methods,
        clippy::disallowed_macros,
        clippy::print_stdout,
        clippy::print_stderr,
        clippy::dbg_macro
    )
)]

mod hypercall;
mod repository;
mod spec;
mod sql;

#[cfg(test)]
#[path = "tests/reader_refusal_tests.rs"]
mod reader_refusal_tests;

pub use hypercall::{
    census_answered, census_contradictions, hypercall_family, hypercall_name, hypercall_rows,
    hypercall_site_rows, hypercall_site_tsv, hypercall_tsv, hypercall_unresolved_rows,
    hypercall_unresolved_tsv, HypercallCensus, HypercallName, HypercallRow, HypercallSiteRow,
    HypercallState, HypercallUnresolvedRow, Lv1Entry, NameSource, UnknownSitePup,
};
pub use repository::{
    replace_repository_reads, repository_read_rows, repository_read_rows_of, repository_read_tsv,
    repository_rows, repository_tsv, MixedRepositoryRead, RepositoryReadRow, RepositoryRow,
    RepositoryTableError,
};
pub use spec::{
    files, manifest, GATE, HYPERCALL, HYPERCALL_FAMILIES, HYPERCALL_GATE, HYPERCALL_LEAVES,
    HYPERCALL_LV1_ENTRIES, HYPERCALL_NAME_SOURCES, HYPERCALL_REGENERATE, HYPERCALL_SITE,
    HYPERCALL_STATES, HYPERCALL_UNRESOLVED, REGENERATE, REPOSITORY, REPOSITORY_GATE,
    REPOSITORY_LOGGED_FIRMWARE, REPOSITORY_READ, REPOSITORY_READ_BASES, REPOSITORY_READ_STATES,
    REPOSITORY_REGENERATE, REPOSITORY_SOURCES, REPOSITORY_UNOBSERVED, SCHEMA_VERSION,
    SHARED_TABLES, TABLES,
};
pub use sql::{build_sql, schema_sql, SHARED_TABLE_DIR};
