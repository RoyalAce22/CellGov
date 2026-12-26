//! Validates and changes the tables of documented hardware and firmware facts.
//! The `cellgov dev ref facts` commands write the tables, and the
//! `facts_archive` integration test regenerates the rendered files.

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

mod change;
mod check;
mod facts_line;
mod rows;
mod spec;
mod sql;

pub use change::{
    change_tables, Change, ChangeError, ChangedTables, FactEdit, NewFact, TableChange,
};
pub use check::{check_tables, ArchiveNames};
pub use facts_line::{facts_line, tag_mentions, FactsLineError, FACTS_PREFIX};
pub use rows::{
    check_archive_tags, is_fact_id, read_tables, Address, CitationRow, FactRow, FactTables,
    FactTagRow, FactsError, TableTexts, Tag, TagRow,
};
pub use spec::{
    files, manifest, Status, TagKind, EVIDENCE, FACT, FACT_CITATION, FACT_TAG, GATE, REGENERATE,
    ROW_GATE, SCHEMA_VERSION, SHARED_TABLES, STATUSES, TABLES, TAG, TAG_KINDS,
};
pub use sql::{build_sql, schema_sql, SHARED_TABLE_DIR};
