//! The archive table files under an output directory: how a command finds,
//! reads and writes them.

use std::path::{Path, PathBuf};

use cellgov_archive::{ArchiveError, Table, TableSpec};

/// Why a command did not read or write an archive table file.
#[derive(Debug, thiserror::Error)]
pub(crate) enum TableFileError {
    #[error(
        "existing tables are partial under {}; {} must all be present or all absent",
        dir.display(),
        tables.iter().map(|table| format!("{table}.tsv")).collect::<Vec<_>>().join(", ")
    )]
    Partial {
        dir: PathBuf,
        tables: Vec<&'static str>,
    },
    #[error("read existing {}: {source}", path.display())]
    Read {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("parse existing {}: {source}", path.display())]
    Parse {
        path: PathBuf,
        #[source]
        source: Box<ArchiveError>,
    },
    #[error("render {table}.tsv: {source}")]
    Render {
        table: &'static str,
        #[source]
        source: Box<ArchiveError>,
    },
    #[error("create output directory {}: {source}", path.display())]
    CreateOutput {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("write {}: {source}", path.display())]
    Write {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
}

/// The file of table `spec` under `dir`.
pub(super) fn table_path(dir: &Path, spec: &TableSpec) -> PathBuf {
    dir.join(spec.file())
}

/// The file of table `spec` under `dir` for a report, with `/` before the
/// table's own part on every host.
pub(super) fn shown_path(dir: &Path, spec: &TableSpec) -> String {
    format!("{}/{}", dir.display(), spec.file())
}

/// Whether `dir` holds the files of `specs`.
///
/// # Errors
///
/// - Returns [`TableFileError::Partial`] if `dir` holds only some of them.
/// - Returns [`TableFileError::Read`] if the host does not tell.
pub(super) fn all_present(
    dir: &Path,
    specs: &[&'static TableSpec],
) -> Result<bool, TableFileError> {
    let mut present = 0;
    for spec in specs {
        let path = table_path(dir, spec);
        match path.try_exists() {
            Ok(exists) => present += usize::from(exists),
            Err(source) => return Err(TableFileError::Read { path, source }),
        }
    }
    if present != 0 && present != specs.len() {
        return Err(TableFileError::Partial {
            dir: dir.to_path_buf(),
            tables: specs.iter().map(|spec| spec.name).collect(),
        });
    }
    Ok(present != 0)
}

/// Reads the text of table `spec` under `dir`.
pub(super) fn read_text(dir: &Path, spec: &TableSpec) -> Result<String, TableFileError> {
    let path = table_path(dir, spec);
    std::fs::read_to_string(&path).map_err(|source| TableFileError::Read { path, source })
}

/// Reads and parses table `spec` under `dir`.
pub(super) fn read_table(dir: &Path, spec: &'static TableSpec) -> Result<Table, TableFileError> {
    let text = read_text(dir, spec)?;
    cellgov_archive::parse(spec, &text).map_err(|source| parse_error(dir, spec, source))
}

/// Reads table `spec` under `dir`, and turns it into rows with `rows`.
pub(super) fn read_rows<T>(
    dir: &Path,
    spec: &'static TableSpec,
    rows: fn(&Table) -> Result<Vec<T>, ArchiveError>,
) -> Result<Vec<T>, TableFileError> {
    rows(&read_table(dir, spec)?).map_err(|source| parse_error(dir, spec, source))
}

fn parse_error(dir: &Path, spec: &TableSpec, source: ArchiveError) -> TableFileError {
    TableFileError::Parse {
        path: table_path(dir, spec),
        source: Box::new(source),
    }
}

/// The rendered text of table `spec`, or the error that names the table.
pub(super) fn render(
    spec: &TableSpec,
    rendered: Result<String, ArchiveError>,
) -> Result<String, TableFileError> {
    rendered.map_err(|source| TableFileError::Render {
        table: spec.name,
        source: Box::new(source),
    })
}

/// Writes `text` to the file of table `spec` under `dir`, and makes its directory.
pub(super) fn write_table(dir: &Path, spec: &TableSpec, text: &str) -> Result<(), TableFileError> {
    write_text(&table_path(dir, spec), text)
}

/// Writes `text` to the archive file at `path`, and makes its directory.
pub(super) fn write_text(path: &Path, text: &str) -> Result<(), TableFileError> {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(parent).map_err(|source| TableFileError::CreateOutput {
        path: parent.to_path_buf(),
        source,
    })?;
    std::fs::write(path, text).map_err(|source| TableFileError::Write {
        path: path.to_path_buf(),
        source,
    })
}

#[cfg(test)]
#[path = "tests/table_files_tests.rs"]
mod tests;
