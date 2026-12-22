//! The three sources, and the plan that maps each table to its files.

use std::path::Path;

use cellgov_lv2_archive::{TableSpec, View, CENSUS};

use crate::error::RefDbError;

/// One text source under the reference directory.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Source {
    /// The source name, and its directory under the reference directory.
    pub name: &'static str,
    /// The tables that the source reads from the source that owns them.
    pub borrowed: &'static [TableSpec],
    /// The tables that the source owns, under its `tables/` directory.
    pub own: &'static [TableSpec],
    /// Whether the source owns the census table, one file per firmware
    /// under its `census/` directory.
    pub census: bool,
    /// The views of the source's `sql/schema.sql`.
    pub views: &'static [View],
    /// The schema that the archive generates from its table specifications.
    pub schema: fn() -> String,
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

/// Every source, in build order: the hypercall names of LV1 resolve the
/// `hcall:` tags of the facts.
pub(crate) const SOURCES: &[Source] = &[LV2, LV1, FACTS];

/// One table of the database and the files its rows come from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PlannedTable {
    /// The source that owns the table.
    pub source: &'static str,
    /// The table spec.
    pub spec: &'static TableSpec,
    /// The files, relative to the reference directory, with `/` separators.
    pub files: Vec<String>,
}

/// Maps each table of `sources` to its owner and its files.
///
/// `census_files` lists the census files of the source that owns the
/// census, relative to that source's directory.
///
/// # Errors
///
/// - [`RefDbError::TableConflict`] if two sources own one table name, or
///   if a source borrows a table under a spec that differs from its
///   owner's.
/// - [`RefDbError::BorrowedTableMissing`] if a source borrows a table
///   that no source owns.
pub(crate) fn plan(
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
    Ok(tables)
}

/// The census files under `<reference_dir>/<source>/census/`, sorted,
/// relative to the source directory.
///
/// # Errors
///
/// [`RefDbError::Io`] if the directory cannot be listed.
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

/// The `sql/schema.sql` file of each source, relative to the reference
/// directory.
pub(crate) fn schema_files(sources: &[Source]) -> Vec<String> {
    sources
        .iter()
        .map(|source| format!("{}/sql/schema.sql", source.name))
        .collect()
}

#[cfg(test)]
#[path = "tests/source_tests.rs"]
mod tests;
