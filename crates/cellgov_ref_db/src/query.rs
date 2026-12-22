//! The read-only SQL interface.

use std::path::Path;

use rusqlite::fallible_iterator::FallibleIterator;
use rusqlite::hooks::{AuthAction, AuthContext, Authorization};
use rusqlite::{Batch, Connection, ErrorCode, OpenFlags};

use crate::{db_path, ensure, RefDbError};

pub use rusqlite::types::Value as Cell;

/// The column names and values in the order that SQLite returns them.
#[derive(Debug, PartialEq)]
pub struct QueryResult {
    /// One name per column, even for an empty result.
    pub columns: Vec<String>,
    /// One value per column of each row.
    pub rows: Vec<Vec<Cell>>,
}

/// A read-only connection to the shared reference database.
pub struct RefDb {
    connection: Connection,
}

fn authorize(context: AuthContext<'_>) -> Authorization {
    match context.action {
        AuthAction::Select
        | AuthAction::Read { .. }
        | AuthAction::Function { .. }
        | AuthAction::Recursive => Authorization::Allow,
        AuthAction::Pragma { pragma_name, .. }
            if matches!(
                pragma_name.to_ascii_lowercase().as_str(),
                "table_info"
                    | "table_xinfo"
                    | "table_list"
                    | "foreign_key_list"
                    | "index_list"
                    | "index_info"
                    | "index_xinfo"
            ) =>
        {
            Authorization::Allow
        }
        _ => Authorization::Deny,
    }
}

fn query_error(error: rusqlite::Error) -> RefDbError {
    match error.sqlite_error_code() {
        Some(ErrorCode::AuthorizationForStatementDenied | ErrorCode::ReadOnly) => {
            RefDbError::WriteRefused
        }
        _ => RefDbError::Sqlite(error),
    }
}

impl RefDb {
    /// Opens the database under the reference directory after a freshness check.
    ///
    /// # Errors
    ///
    /// Returns the error if the freshness check, rebuild, or SQLite setup fails.
    pub fn open(reference_dir: &Path) -> Result<Self, RefDbError> {
        ensure(reference_dir)?;
        let mut connection =
            Connection::open_with_flags(db_path(reference_dir), OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        // SQLite can run a PRAGMA at prepare time and classifies ATTACH as read-only.
        connection.authorizer(Some(authorize))?;
        Ok(Self { connection })
    }

    /// Runs a single read-only SQL statement.
    ///
    /// SQLite parses the statement boundaries, so semicolons in strings and comments do not end statements.
    ///
    /// # Errors
    ///
    /// - [`RefDbError::EmptyStatement`] if the input contains no SQL statement.
    /// - [`RefDbError::QueryNul`] for a zero byte in the query text.
    /// - [`RefDbError::MultipleStatements`] if SQLite prepares a second statement.
    /// - [`RefDbError::WriteRefused`] for writes and connection changes.
    /// - [`RefDbError::Sqlite`] for SQL and data errors.
    pub fn sql(&self, sql: &str) -> Result<QueryResult, RefDbError> {
        // SQLite stops parsing at a zero byte even when given the full byte count.
        if let Some(offset) = sql.find('\0') {
            return Err(RefDbError::QueryNul { offset });
        }
        let mut batch = Batch::new(&self.connection, sql);
        let mut statement = batch
            .next()
            .map_err(query_error)?
            .ok_or(RefDbError::EmptyStatement)?;
        if batch.next().map_err(query_error)?.is_some() {
            return Err(RefDbError::MultipleStatements);
        }
        if !statement.readonly() {
            return Err(RefDbError::WriteRefused);
        }
        Self::collect(&mut statement, [])
    }

    pub(super) fn bound(
        &self,
        sql: &str,
        params: impl rusqlite::Params,
    ) -> Result<QueryResult, RefDbError> {
        let mut statement = self.connection.prepare(sql).map_err(query_error)?;
        Self::collect(&mut statement, params)
    }

    fn collect(
        statement: &mut rusqlite::Statement<'_>,
        params: impl rusqlite::Params,
    ) -> Result<QueryResult, RefDbError> {
        let mut rows = Vec::new();
        let mut cursor = statement.query(params).map_err(query_error)?;
        // SQLite can recompile the statement on the first step after a schema change.
        while let Some(row) = cursor.next().map_err(query_error)? {
            rows.push(
                (0..row.as_ref().column_count())
                    .map(|i| row.get(i))
                    .collect::<Result<_, _>>()?,
            );
        }
        drop(cursor);
        let columns = statement.column_names().map(str::to_owned).collect();
        Ok(QueryResult { columns, rows })
    }
}

#[cfg(test)]
#[path = "tests/query_tests.rs"]
mod tests;
