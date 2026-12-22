//! Maps each archive table to its owner and input files.

use std::path::Path;

use cellgov_archive::{TableSpec, View};
use cellgov_lv2_archive::CENSUS;

use crate::error::RefDbError;

/// One text source under the reference directory.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Source {
    /// The source name, which is also its directory name under the reference directory.
    pub name: &'static str,
    /// Tables that another source owns.
    pub borrowed: &'static [TableSpec],
    /// Tables that this source owns and stores under `tables/`.
    pub own: &'static [TableSpec],
    /// Whether the source owns the census table.
    /// The source stores one file per firmware version under `census/`.
    pub census: bool,
    /// The views of the source's `sql/schema.sql`.
    pub views: &'static [View],
    /// The schema that the archive generates from its table specifications.
    pub schema: fn() -> String,
}

impl Source {
    /// The archive's schema file, relative to the reference directory.
    pub(crate) fn schema_file(&self) -> String {
        format!("{}/sql/schema.sql", self.name)
    }
}

/// The LV2 census.
pub(crate) const LV2: Source = Source {
    name: "lv2",
    borrowed: &[],
    own: cellgov_lv2_archive::TABLES,
    census: true,
    views: cellgov_lv2_archive::VIEWS,
    schema: cellgov_lv2_archive::schema_sql,
};

/// The LV1 census.
pub(crate) const LV1: Source = Source {
    name: "lv1",
    borrowed: cellgov_lv1_archive::SHARED_TABLES,
    own: cellgov_lv1_archive::TABLES,
    census: false,
    views: &[],
    schema: cellgov_lv1_archive::schema_sql,
};

/// The facts.
pub(crate) const FACTS: Source = Source {
    name: "facts",
    borrowed: cellgov_facts_archive::SHARED_TABLES,
    own: cellgov_facts_archive::TABLES,
    census: false,
    views: &[],
    schema: cellgov_facts_archive::schema_sql,
};

/// The sources in build order.
/// The facts archive needs the LV1 hypercall names and LV2 syscall numbers to resolve its tags.
pub(crate) const SOURCES: &[Source] = &[LV2, LV1, FACTS];

/// One table of the database and the files its rows come from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PlannedTable {
    /// The source that owns the table.
    pub source: &'static str,
    /// The table spec.
    pub spec: &'static TableSpec,
    /// The file paths relative to the reference directory. Each path uses `/` separators.
    pub files: Vec<String>,
}

/// Maps each table of `sources` to its owner and its files.
///
/// Pass census file paths relative to the directory of the source that owns the census.
///
/// # Errors
///
/// - [`RefDbError::TableConflict`] in either of these cases:
///   - Two sources own the same table name.
///   - A borrowed table's spec differs from its owner's spec.
/// - [`RefDbError::BorrowedTableMissing`] if a source borrows a table
///   that no source owns.
pub(crate) fn plan(
    sources: &[Source],
    census_files: &[String],
) -> Result<Vec<PlannedTable>, RefDbError> {
    let tables = plan_owned_tables(sources, census_files)?;
    check_borrowed_tables(sources, &tables)?;
    Ok(tables)
}

fn plan_owned_tables(
    sources: &[Source],
    census_files: &[String],
) -> Result<Vec<PlannedTable>, RefDbError> {
    let mut tables: Vec<PlannedTable> = Vec::new();
    for source in sources {
        let census = source.census.then_some(&CENSUS);
        for spec in source.own.iter().chain(census) {
            if let Some(owner) = tables.iter().find(|t| t.spec.name == spec.name) {
                return Err(RefDbError::TableConflict {
                    table: spec.name,
                    first: owner.source,
                    second: source.name,
                });
            }
            let files = if spec.name == CENSUS.name {
                census_files
                    .iter()
                    .map(|file| format!("{}/{file}", source.name))
                    .collect()
            } else {
                vec![format!("{}/{}", source.name, spec.file())]
            };
            tables.push(PlannedTable {
                source: source.name,
                spec,
                files,
            });
        }
    }
    Ok(tables)
}

fn check_borrowed_tables(sources: &[Source], tables: &[PlannedTable]) -> Result<(), RefDbError> {
    for source in sources {
        for spec in source.borrowed {
            let Some(owner) = tables.iter().find(|t| t.spec.name == spec.name) else {
                return Err(RefDbError::BorrowedTableMissing {
                    table: spec.name,
                    source_name: source.name,
                });
            };
            if owner.spec != spec {
                return Err(RefDbError::TableConflict {
                    table: spec.name,
                    first: owner.source,
                    second: source.name,
                });
            }
        }
    }
    Ok(())
}

/// Lists sorted `.tsv` paths under `census/`, relative to the source directory.
///
/// # Errors
///
/// Returns [`RefDbError::Io`] if a read of the directory or one of its entries fails.
pub(crate) fn census_files(reference_dir: &Path, source: &str) -> Result<Vec<String>, RefDbError> {
    let dir = reference_dir.join(source).join("census");
    let io = |source| RefDbError::Io {
        path: dir.clone(),
        source,
    };
    let mut files = Vec::new();
    for entry in std::fs::read_dir(&dir).map_err(io)? {
        let name = entry.map_err(io)?.file_name();
        let name = name.to_string_lossy();
        if name.ends_with(".tsv") {
            files.push(format!("census/{name}"));
        }
    }
    files.sort();
    Ok(files)
}

/// The census file list as stored in the database metadata.
pub(crate) fn census_manifest(files: &[String]) -> String {
    files.join("\n")
}

#[cfg(test)]
#[path = "tests/source_tests.rs"]
mod tests;
