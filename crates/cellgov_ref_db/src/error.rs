//! Errors from reference database builds and queries.

use std::path::PathBuf;

use cellgov_lv2_archive::ArchiveError;

/// Why a build, a staleness check or a query fails.
#[derive(Debug, thiserror::Error)]
pub enum RefDbError {
    /// The archive schema differs from the table specifications in this build.
    #[error("{}: schema differs from the archive specification", .0.display())]
    SchemaMismatch(PathBuf),
    /// The LV2 census files differ from the set of firmware versions with kernels.
    #[error("LV2 census files: missing {missing:?}, unexpected {unexpected:?}")]
    CensusMismatch {
        /// Files that the kernel and PUP tables require.
        missing: Vec<String>,
        /// Files without a matching kernel.
        unexpected: Vec<String>,
    },
    /// A file operation on an archive input or database fails.
    #[error("{}: {source}", path.display())]
    Io {
        /// The file or directory.
        path: PathBuf,
        /// The I/O error.
        #[source]
        source: std::io::Error,
    },
    /// A source table breaks a rule of its table spec.
    #[error("{}: {source}", path.display())]
    Table {
        /// The table file.
        path: PathBuf,
        /// The validation error for the table.
        #[source]
        source: Box<ArchiveError>,
    },
    /// A table has multiple owners or a borrowed spec differs from its owner's spec.
    #[error("table {table}: {first} and {second} define it in two ways")]
    TableConflict {
        /// The table name.
        table: &'static str,
        /// The source that owns the table.
        first: &'static str,
        /// The source with the conflicting definition.
        second: &'static str,
    },
    /// A source borrows a table that no source owns.
    #[error("table {table}: {source_name} borrows it, and no source owns it")]
    BorrowedTableMissing {
        /// The table name.
        table: &'static str,
        /// The source that borrows it.
        source_name: &'static str,
    },
    /// A key cell does not match the required format or value.
    #[error("{table} row {row_key}: {column} {value:?} is not {expected}")]
    BadKey {
        /// The table.
        table: &'static str,
        /// The row's key cells, joined by `|`.
        row_key: String,
        /// The column.
        column: &'static str,
        /// The cell.
        value: String,
        /// The required format or value.
        expected: &'static str,
    },
    /// A fact tag names a hypercall that `hypercall.tsv` does not name.
    #[error("fact {fact_id}: tag {tag} names no hypercall of hypercall.tsv")]
    UnknownHypercall {
        /// The fact.
        fact_id: String,
        /// The tag.
        tag: String,
    },
    /// SQLite refuses a statement.
    #[error("sqlite: {0}")]
    Sqlite(#[from] rusqlite::Error),
    /// The query text holds no statement.
    #[error("the query holds no statement")]
    EmptyStatement,
    /// A zero byte would end the SQL text early.
    #[error("the query contains a zero byte at byte offset {offset}")]
    QueryNul {
        /// The byte offset from the start of the query.
        offset: usize,
    },
    /// The query text holds more than one statement.
    #[error("the query holds more than one statement")]
    MultipleStatements,
    /// The statement writes data or changes the read-only connection.
    #[error("the statement writes, and the reference database is read-only")]
    WriteRefused,
}
