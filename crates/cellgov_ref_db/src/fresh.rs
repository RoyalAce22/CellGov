//! Compare the source files and schema version with the local database.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use rusqlite::{Connection, Error, OpenFlags};

use crate::source::{census_files, census_manifest, plan, Source, LV2, SOURCES};
use crate::{build, db_path, RefDbError, SCHEMA_VERSION};

/// Why the reference database needs a build.
#[derive(Debug, PartialEq, Eq)]
pub enum Stale {
    /// No local database exists.
    Missing,
    /// The database lacks the current schema version.
    Schema,
    /// The list of census files changed.
    Census,
    /// This input file changed after the build started.
    Newer(PathBuf),
}

/// The result of a database freshness check.
#[derive(Debug, PartialEq, Eq)]
pub enum Freshness {
    /// The schema and census file list match, and no input changed after the build started.
    Fresh,
    /// A new build is necessary.
    Stale(Stale),
}

/// Checks the local database without creating or changing any file.
///
/// # Errors
///
/// Returns an error if the check cannot read an input or inspect the database.
pub fn staleness(root: &Path) -> Result<Freshness, RefDbError> {
    let path = db_path(root);
    let built = match fs::metadata(&path).and_then(|m| m.modified()) {
        Ok(time) => time,
        Err(err) if err.kind() == ErrorKind::NotFound => {
            return Ok(Freshness::Stale(Stale::Missing))
        }
        Err(source) => return Err(RefDbError::Io { path, source }),
    };
    let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let Some(files) = current_census_metadata(&db)? else {
        return Ok(Freshness::Stale(Stale::Schema));
    };
    let census = census_files(root, LV2.name)?;
    if files != census_manifest(&census) {
        return Ok(Freshness::Stale(Stale::Census));
    }
    check_input_timestamps(root, &census, built)
}

/// Reads the recorded census list when the database has the current schema.
fn current_census_metadata(db: &Connection) -> Result<Option<String>, RefDbError> {
    let columns: i64 = db.query_row(
        "SELECT count(*) FROM pragma_table_info('meta')
         WHERE name IN ('schema_version', 'census_files')",
        [],
        |row| row.get(0),
    )?;
    if columns != 2 {
        return Ok(None);
    }
    let meta = db.query_one("SELECT schema_version, census_files FROM meta", [], |row| {
        Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
    });
    let (version, files) = match meta {
        Ok(row) => row,
        Err(
            Error::QueryReturnedNoRows
            | Error::QueryReturnedMoreThanOneRow
            | Error::InvalidColumnType(..),
        ) => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    Ok((version == i64::from(SCHEMA_VERSION)).then_some(files))
}

/// Reports the first input file with a timestamp newer than the database.
fn check_input_timestamps(
    root: &Path,
    census: &[String],
    built: SystemTime,
) -> Result<Freshness, RefDbError> {
    let tables = plan(SOURCES, census)?;
    let inputs = SOURCES
        .iter()
        .map(Source::schema_file)
        .chain(tables.into_iter().flat_map(|t| t.files));
    for input in inputs {
        let path = root.join(input);
        let changed = fs::metadata(&path)
            .and_then(|m| m.modified())
            .map_err(|source| RefDbError::Io {
                path: path.clone(),
                source,
            })?;
        if changed > built {
            return Ok(Freshness::Stale(Stale::Newer(path)));
        }
    }
    Ok(Freshness::Fresh)
}

/// Builds the database if necessary and returns the result of the initial freshness check.
///
/// # Errors
///
/// Returns the error from [`staleness`] or [`build`].
pub fn ensure(root: &Path) -> Result<Freshness, RefDbError> {
    let before = staleness(root)?;
    if matches!(before, Freshness::Stale(_)) {
        build(root)?;
    }
    Ok(before)
}

#[cfg(test)]
#[path = "tests/fresh_tests.rs"]
mod tests;
