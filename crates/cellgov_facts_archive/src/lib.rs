//! The facts archive: the text tables under `docs/reference/facts/` that
//! hold the facts CellGov reads from the firmware and the hardware
//! documents, one fact to a row, and the rules they obey.
//!
//! Text in, text out: nothing here opens a file. The `facts_archive`
//! integration test does the I/O for the generated files: it fails when
//! they drift, and writes them under `CELLGOV_REGENERATE=1`.
//!
//! The table machinery and the firmware table come from
//! `cellgov_lv2_archive`. That crate never depends on this one. The
//! runtime never calls this crate.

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

mod facts_line;
mod rows;
mod spec;
mod sql;

pub use facts_line::{facts_line, FactsLine, FactsLineError, FACTS_PREFIX, PAGE_DIR};
pub use rows::{
    check_archive_tags, is_fact_id, read_tables, Address, CitationRow, FactRow, FactTables,
    FactTagRow, FactsError, Status, TableTexts, Tag, TagRow,
};
pub use spec::{
    files, manifest, EVIDENCE, FACT, FACT_CITATION, FACT_TAG, GATE, REGENERATE, ROW_GATE,
    SCHEMA_VERSION, SHARED_TABLES, STATUSES, TABLES, TAG, TAG_KINDS,
};
pub use sql::{build_sql, schema_sql, SHARED_TABLE_DIR};
