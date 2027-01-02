//! Reads and writes the facts tables for `cellgov dev ref facts`.

use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use cellgov_archive::{ArchiveError, Table, TableSpec, FIRMWARE};
use cellgov_facts_archive::{
    change_tables, check_tables, ArchiveNames, Change, ChangeError, FactsError, TableChange,
    TableTexts, FACT, FACT_CITATION, FACT_TAG, TAG,
};
use cellgov_install::store::{rename_with_retry, RenameRefused};
use cellgov_lv1_archive::HYPERCALL;
use cellgov_lv2_archive::PRESENCE;
use cellgov_ref_db::{Cell, QueryResult};

use crate::cli::exit_codes;

/// The lock file, relative to the reference directory. A command creates it and leaves it.
const LOCK_FILE: &str = "facts.lock";

/// Why a command on the facts tables fails.
#[derive(Debug, thiserror::Error)]
pub(crate) enum FactTablesError {
    #[error("{}: {source}", path.display())]
    Read {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("two options read standard input")]
    StdinTwice,
    #[error("{}: {source}", path.display())]
    Lock {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("{}: {source}", path.display())]
    Archive {
        path: PathBuf,
        #[source]
        source: Box<ArchiveError>,
    },
    #[error("{0}")]
    Rules(#[from] FactsError),
    #[error("{0}; no table changed")]
    Change(#[from] ChangeError),
    #[error("{}: {source}; no table changed", path.display())]
    Stage {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("{}: {source}; every table has its old text", path.display())]
    Publish {
        path: PathBuf,
        #[source]
        source: RenameRefused,
    },
    /// The change is complete, but the next query cannot tell that the table is newer.
    #[error(
        "{}: {source}; every table has its new text, but ref.db can keep the old text. \
         Delete docs/reference/ref.db before the next query",
        path.display()
    )]
    Undated {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    /// The tables disagree until the operator restores them.
    #[error(
        "{}: {source}; the tables disagree, because these keep their new text: {}. \
         Restore them with git before the next command",
        path.display(),
        changed.iter().map(|path| path.display().to_string()).collect::<Vec<_>>().join(", ")
    )]
    Torn {
        path: PathBuf,
        #[source]
        source: RenameRefused,
        changed: Vec<PathBuf>,
    },
}

impl FactTablesError {
    pub(crate) fn exit_code(&self) -> i32 {
        match self {
            Self::StdinTwice => exit_codes::USAGE,
            _ => exit_codes::FAILED,
        }
    }
}

/// Checks every row rule of the tables under `reference`, and counts their rows.
pub(super) fn check(reference: &Path) -> Result<QueryResult, FactTablesError> {
    let _lock = lock(reference)?;
    let texts = Texts::read(reference)?;
    let names = archive_names(reference)?;
    let tables = check_tables(&texts.borrow(), &names)?;
    Ok(result(
        ["table", "rows"],
        [
            (TAG.name, tables.tags.len()),
            (FACT.name, tables.facts.len()),
            (FACT_CITATION.name, tables.citations.len()),
            (FACT_TAG.name, tables.fact_tags.len()),
        ]
        .map(|(table, rows)| [table.to_string(), rows.to_string()]),
    ))
}

/// Makes `change` in the tables under `reference`, and lists the tables that it changed.
///
/// The caller reads its input before this call, so no command holds the lock while standard
/// input is open.
pub(super) fn apply(reference: &Path, change: &Change) -> Result<QueryResult, FactTablesError> {
    let _lock = lock(reference)?;
    let texts = Texts::read(reference)?;
    let names = archive_names(reference)?;
    let changed = change_tables(&texts.borrow(), &names, change)?;
    let writes: Vec<FileChange> = changed
        .differences(&texts.borrow())
        .into_iter()
        .map(|TableChange { table, old, new }| FileChange {
            path: table_path(reference, "facts", table),
            old,
            new,
        })
        .collect();
    publish(&writes, |from, to| rename_with_retry(from, to).map(|_| ()))?;
    Ok(result(
        ["changed", "table"],
        writes.iter().map(|write| {
            [
                change.subject().to_string(),
                write.path.display().to_string().replace('\\', "/"),
            ]
        }),
    ))
}

fn result<const N: usize>(
    columns: [&str; N],
    rows: impl IntoIterator<Item = [String; N]>,
) -> QueryResult {
    QueryResult {
        columns: columns.map(String::from).to_vec(),
        rows: rows
            .into_iter()
            .map(|row| row.map(Cell::Text).to_vec())
            .collect(),
    }
}

/// Waits for any other command on these tables, and holds the lock until the file closes.
fn lock(reference: &Path) -> Result<File, FactTablesError> {
    let path = reference.join(LOCK_FILE);
    let locked = File::options()
        .create(true)
        .read(true)
        .write(true)
        .truncate(false)
        .open(&path)
        .and_then(|file| file.lock().map(|()| file));
    locked.map_err(|source| FactTablesError::Lock { path, source })
}

fn table_path(reference: &Path, archive: &str, spec: &TableSpec) -> PathBuf {
    reference.join(archive).join(spec.file())
}

fn read_table(
    reference: &Path,
    archive: &str,
    spec: &TableSpec,
) -> Result<String, FactTablesError> {
    let path = table_path(reference, archive, spec);
    fs::read_to_string(&path).map_err(|source| FactTablesError::Read { path, source })
}

fn archive_names(reference: &Path) -> Result<ArchiveNames, FactTablesError> {
    let table = |archive: &str, spec: &'static TableSpec| -> Result<Table, FactTablesError> {
        let text = read_table(reference, archive, spec)?;
        cellgov_archive::parse(spec, &text).map_err(|source| FactTablesError::Archive {
            path: table_path(reference, archive, spec),
            source: Box::new(source),
        })
    };
    Ok(ArchiveNames::from_tables(
        &table("lv1", &HYPERCALL)?,
        &table("lv2", &PRESENCE)?,
    )?)
}

struct Texts {
    firmware: String,
    tag: String,
    fact: String,
    fact_citation: String,
    fact_tag: String,
}

impl Texts {
    fn read(reference: &Path) -> Result<Self, FactTablesError> {
        Ok(Self {
            firmware: read_table(reference, "lv2", &FIRMWARE)?,
            tag: read_table(reference, "facts", &TAG)?,
            fact: read_table(reference, "facts", &FACT)?,
            fact_citation: read_table(reference, "facts", &FACT_CITATION)?,
            fact_tag: read_table(reference, "facts", &FACT_TAG)?,
        })
    }

    fn borrow(&self) -> TableTexts<'_> {
        TableTexts {
            firmware: &self.firmware,
            tag: &self.tag,
            fact: &self.fact,
            fact_citation: &self.fact_citation,
            fact_tag: &self.fact_tag,
        }
    }
}

struct FileChange<'a> {
    path: PathBuf,
    old: &'a str,
    new: &'a str,
}

fn staged_path(path: &Path) -> PathBuf {
    path.with_extension("tsv.new")
}

fn stage(path: &Path, text: &str) -> std::io::Result<File> {
    let mut file = File::create(staged_path(path))?;
    file.write_all(text.as_bytes())?;
    file.sync_all()?;
    Ok(file)
}

/// Gives a renamed table the current time.
///
/// A rename keeps the time of the staging, and its retries can take seconds. A build of
/// `ref.db` that starts in between reads the old table and is then newer than the new one.
fn date(file: &File) -> std::io::Result<()> {
    file.set_modified(SystemTime::now())
}

/// Replaces every file, or puts the old text back.
///
/// Every new text reaches the disk under a staged name before the first rename.
fn publish(
    writes: &[FileChange<'_>],
    mut rename: impl FnMut(&Path, &Path) -> Result<(), RenameRefused>,
) -> Result<(), FactTablesError> {
    let published = stage_all(writes).and_then(|staged| {
        let mut undated = None;
        for (index, (write, file)) in writes.iter().zip(staged).enumerate() {
            if let Err(source) = rename(&staged_path(&write.path), &write.path) {
                return Err(restore(&writes[..index], &write.path, source, &mut rename));
            }
            if let Err(source) = date(&file) {
                undated.get_or_insert(FactTablesError::Undated {
                    path: write.path.clone(),
                    source,
                });
            }
        }
        undated.map_or(Ok(()), Err)
    });
    if published.is_err() {
        for write in writes {
            // The staged file is absent when its rename landed.
            let _ = fs::remove_file(staged_path(&write.path));
        }
    }
    published
}

fn stage_all(writes: &[FileChange<'_>]) -> Result<Vec<File>, FactTablesError> {
    writes
        .iter()
        .map(|write| {
            stage(&write.path, write.new).map_err(|source| FactTablesError::Stage {
                path: write.path.clone(),
                source,
            })
        })
        .collect()
}

/// Puts the old text back in each replaced file and returns the error for the failed rename.
fn restore(
    replaced: &[FileChange<'_>],
    failed: &Path,
    source: RenameRefused,
    rename: &mut impl FnMut(&Path, &Path) -> Result<(), RenameRefused>,
) -> FactTablesError {
    let path = failed.to_path_buf();
    let changed: Vec<PathBuf> = replaced
        .iter()
        .filter(|write| {
            let Ok(file) = stage(&write.path, write.old) else {
                return true;
            };
            if rename(&staged_path(&write.path), &write.path).is_err() {
                return true;
            }
            // The table has its old text whether or not this works, and the command fails.
            let _ = date(&file);
            false
        })
        .map(|write| write.path.clone())
        .collect();
    if changed.is_empty() {
        FactTablesError::Publish { path, source }
    } else {
        FactTablesError::Torn {
            path,
            source,
            changed,
        }
    }
}

#[cfg(test)]
#[path = "tests/tables_tests.rs"]
mod tests;
