//! Build the reference tables and their cross-archive keys in a new file.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use cellgov_facts_archive::{TagKind, FACT, FACT_TAG};
use cellgov_lv2_archive::{create_table_sql, parse, NONE};
use rusqlite::{params, params_from_iter, Connection, Statement};

use crate::keys::{fact_tag_keys, resolve_tag, row_key, row_keys, tag_text, KeyKind};
use crate::source::{census_files, census_manifest, plan, PlannedTable, LV2, SOURCES};
use crate::RefDbError;

/// The database name under the reference directory.
pub const DB_FILE: &str = "ref.db";

/// Identifies the layout of the shared tables and the rules for reference keys.
pub const SCHEMA_VERSION: u32 = 2;

/// The database path for a directory such as `docs/reference`.
pub fn db_path(reference_dir: &Path) -> PathBuf {
    reference_dir.join(DB_FILE)
}

fn read(path: PathBuf) -> Result<String, RefDbError> {
    fs::read_to_string(&path).map_err(|source| RefDbError::Io { path, source })
}

fn create_schema(
    db: &Connection,
    tables: &[PlannedTable],
    census: &[String],
) -> Result<(), RefDbError> {
    for table in tables {
        db.execute_batch(&create_table_sql(table.spec))?;
    }
    for view in SOURCES.iter().flat_map(|s| s.views) {
        db.execute_batch(&format!("CREATE VIEW {} AS {};", view.name, view.select))?;
    }
    create_reference_tables(db, census)
}

fn create_reference_tables(db: &Connection, census: &[String]) -> Result<(), RefDbError> {
    let kinds = KeyKind::ALL
        .iter()
        .map(|k| format!("'{}'", k.label()))
        .collect::<Vec<_>>()
        .join(", ");
    db.execute_batch(&format!(
        r#"
        CREATE TABLE meta (schema_version INTEGER NOT NULL, census_files TEXT NOT NULL) STRICT;
        CREATE TABLE ref_key (
            source TEXT NOT NULL, "table" TEXT NOT NULL, row_key TEXT NOT NULL,
            kind TEXT NOT NULL CHECK (kind IN ({kinds})), value TEXT NOT NULL,
            lo INTEGER, hi INTEGER
        ) STRICT;"#
    ))?;
    db.execute(
        "INSERT INTO meta VALUES (?, ?)",
        params![SCHEMA_VERSION, census_manifest(census)],
    )?;
    Ok(())
}

fn import(
    db: &Connection,
    root: &Path,
    table: &PlannedTable,
    insert_key: &mut Statement<'_>,
    numbers: &mut BTreeMap<String, i64>,
) -> Result<(), RefDbError> {
    let spec = table.spec;
    let placeholders = vec!["?"; spec.columns.len()].join(",");
    let mut insert = db.prepare(&format!(
        "INSERT INTO {} VALUES ({placeholders})",
        spec.name
    ))?;
    for file in &table.files {
        let path = root.join(file);
        let text = read(path.clone())?;
        let parsed = parse(spec, &text).map_err(|source| RefDbError::Table {
            path,
            source: Box::new(source),
        })?;
        for row in &parsed.rows {
            insert_row(table, row, &mut insert, insert_key, numbers)?;
        }
    }
    record_call_numbers(db, spec.name, numbers)
}

fn insert_row(
    table: &PlannedTable,
    row: &[String],
    insert: &mut Statement<'_>,
    insert_key: &mut Statement<'_>,
    numbers: &BTreeMap<String, i64>,
) -> Result<(), RefDbError> {
    let spec = table.spec;
    // STRICT tables convert the validated decimal strings to INTEGER.
    let cells = spec
        .columns
        .iter()
        .zip(row)
        .map(|(col, cell)| (!(col.nullable && cell == NONE)).then_some(cell));
    insert.execute(params_from_iter(cells))?;
    let (name, keys) = if spec.name == FACT_TAG.name {
        let cell = |column| {
            spec.columns
                .iter()
                .zip(row)
                .find_map(|(spec, value)| (spec.name == column).then_some(value.as_str()))
                .ok_or_else(|| RefDbError::BadKey {
                    table: spec.name,
                    row_key: row_key(spec, row),
                    column,
                    value: NONE.to_string(),
                    expected: "a cell in the fact tag row",
                })
        };
        (
            FACT.name,
            fact_tag_keys(cell("fact_id")?, cell("tag")?, |tag| {
                numbers.get(tag).copied()
            })?,
        )
    } else {
        (spec.name, row_keys(spec, row)?)
    };
    for key in keys {
        insert_key.execute(params![
            table.source,
            name,
            key.row_key,
            key.kind.label(),
            key.value,
            key.lo,
            key.hi
        ])?;
    }
    Ok(())
}

/// Records the call numbers that fact tags can name.
fn record_call_numbers(
    db: &Connection,
    table: &str,
    numbers: &mut BTreeMap<String, i64>,
) -> Result<(), RefDbError> {
    if table == "presence" {
        let mut ordinals = db.prepare("SELECT ordinal FROM presence")?;
        for ordinal in ordinals.query_map([], |row| row.get::<_, i64>(0))? {
            let ordinal = ordinal?;
            numbers.insert(tag_text(TagKind::Syscall, ordinal), ordinal);
        }
        return Ok(());
    }
    if table != "hypercall" {
        return Ok(());
    }
    let mut names =
        db.prepare("SELECT name, number FROM hypercall WHERE name IS NOT NULL ORDER BY number")?;
    for row in names.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))? {
        let (name, number): (String, i64) = row?;
        if numbers
            .insert(tag_text(TagKind::Hypercall, &name), number)
            .is_some()
        {
            return Err(RefDbError::BadKey {
                table: "hypercall",
                row_key: number.to_string(),
                column: "name",
                value: name,
                expected: "a unique hypercall name",
            });
        }
    }
    Ok(())
}

// The facts archive requires every tag to resolve, even before a fact uses it.
// The row import checks assigned tags so it can report the fact ID.
fn check_unused_tags(db: &Connection, numbers: &BTreeMap<String, i64>) -> Result<(), RefDbError> {
    let mut unused =
        db.prepare("SELECT tag FROM tag EXCEPT SELECT tag FROM fact_tag ORDER BY tag")?;
    for tag in unused.query_map([], |row| row.get::<_, String>(0))? {
        resolve_tag(None, &tag?, |name| numbers.get(name).copied())?;
    }
    Ok(())
}

// Each firmware version with a kernel has one census, even if two PUPs share that version.
fn check_census(db: &Connection, census: &[String]) -> Result<(), RefDbError> {
    let mut versions = db.prepare("SELECT DISTINCT fw FROM kernel JOIN pup USING (pup_sha256)")?;
    let expected = versions
        .query_map([], |row| {
            let fw: String = row.get(0)?;
            Ok(cellgov_lv2_archive::census_file(&fw))
        })?
        .collect::<Result<BTreeSet<_>, _>>()?;
    let actual: BTreeSet<_> = census.iter().cloned().collect();
    if expected != actual {
        return Err(RefDbError::CensusMismatch {
            missing: expected.difference(&actual).cloned().collect(),
            unexpected: actual.difference(&expected).cloned().collect(),
        });
    }
    Ok(())
}

pub(crate) fn populate(root: &Path, path: &Path) -> Result<(), RefDbError> {
    let census = census_files(root, LV2.name)?;
    let tables = plan(SOURCES, &census)?;
    check_source_schemas(root)?;
    let mut db = Connection::open(path)?;
    db.execute_batch("PRAGMA foreign_keys = ON;")?;
    let tx = db.transaction()?;
    // A withdrawn fact can name a replacement that appears later in the table.
    tx.execute_batch("PRAGMA defer_foreign_keys = ON;")?;
    create_schema(&tx, &tables, &census)?;
    let numbers = import_tables(&tx, root, &tables)?;
    check_census(&tx, &census)?;
    check_unused_tags(&tx, &numbers)?;
    tx.execute_batch(
        "CREATE INDEX ref_range ON ref_key(kind, lo, hi);
                      CREATE INDEX ref_value ON ref_key(kind, value);",
    )?;
    tx.commit()?;
    db.close().map_err(|(_, err)| RefDbError::Sqlite(err))
}

fn check_source_schemas(root: &Path) -> Result<(), RefDbError> {
    for source in SOURCES {
        let path = root.join(source.schema_file());
        if read(path.clone())?.lines().ne((source.schema)().lines()) {
            return Err(RefDbError::SchemaMismatch(path));
        }
    }
    Ok(())
}

/// Returns the call numbers for the tags in the imported tables.
fn import_tables(
    db: &Connection,
    root: &Path,
    tables: &[PlannedTable],
) -> Result<BTreeMap<String, i64>, RefDbError> {
    let mut insert_key = db.prepare("INSERT INTO ref_key VALUES (?, ?, ?, ?, ?, ?, ?)")?;
    let mut numbers = BTreeMap::new();
    for table in tables {
        import(db, root, table, &mut insert_key, &mut numbers)?;
    }
    drop(insert_key);
    Ok(numbers)
}

/// Replaces the database only after SQLite closes the completed file.
///
/// The file carries the time at which the build started. An input that changes
/// during the build is newer than the database, so the next freshness check
/// rebuilds it.
///
/// # Errors
///
/// A failed build leaves the previous database in place.
/// Errors can come from the archive inputs, SQLite, or file operations.
pub fn build(reference_dir: &Path) -> Result<(), RefDbError> {
    build_with(reference_dir, populate)
}

pub(crate) fn build_with(
    reference_dir: &Path,
    populate: impl FnOnce(&Path, &Path) -> Result<(), RefDbError>,
) -> Result<(), RefDbError> {
    let path = db_path(reference_dir);
    let io = |source| RefDbError::Io {
        path: path.clone(),
        source,
    };
    let temp = tempfile::NamedTempFile::new_in(reference_dir).map_err(io)?;
    let started = temp
        .as_file()
        .metadata()
        .and_then(|m| m.modified())
        .map_err(io)?;
    let temp = temp.into_temp_path();
    populate(reference_dir, &temp)?;
    fs::File::options()
        .write(true)
        .open(&temp)
        .and_then(|file| file.set_modified(started))
        .map_err(io)?;
    temp.persist(&path).map_err(|error| io(error.error))
}

#[cfg(test)]
#[path = "tests/builder_tests.rs"]
mod tests;
