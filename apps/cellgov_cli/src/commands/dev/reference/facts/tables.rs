//! Reads and writes the facts tables for `cellgov dev ref facts`.

use std::fs::File;
use std::path::{Path, PathBuf};

use cellgov_archive::FIRMWARE;
use cellgov_facts_archive::{
    change_tables, check_tables, ArchiveNames, Change, ChangeError, FactsError, TableChange,
    TableTexts, FACT, FACT_CITATION, FACT_TAG, TAG,
};
use cellgov_install::store::{
    old_text_path, refuse_kept_old_texts, replace_files, FileChange, ReplaceFilesError,
};
use cellgov_lv1_archive::HYPERCALL;
use cellgov_lv2_archive::PRESENCE;
use cellgov_ref_db::{Cell, QueryResult};

use crate::cli::exit_codes;
use crate::commands::dev::table_files::{read_table, read_text, table_path, TableFileError};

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
    #[error("{0}")]
    Rules(#[from] FactsError),
    #[error(transparent)]
    Table(#[from] TableFileError),
    #[error("{0}; no table changed")]
    Change(#[from] ChangeError),
    #[error("{}", replace_text(.0))]
    Replace(#[from] ReplaceFilesError),
}

/// What the tables hold after `error`, and what the operator does next.
fn replace_text(error: &ReplaceFilesError) -> String {
    match error {
        // An earlier change can stop before, between or after its renames, so neither side is
        // right in every case. An old text keeps its time, as in `Torn`.
        ReplaceFilesError::OldTextKept { paths } => format!(
            "an earlier change left {old}; no table changed. Compare each with its table. Keep \
             the old text in every table or the new text in every table, and delete {old}{}",
            stale_database(paths),
            old = old_texts(paths)
        ),
        ReplaceFilesError::OldTextStays { paths, source } => format!(
            "{source}; every table has its new text. Before the next command, delete {}",
            old_texts(paths)
        ),
        ReplaceFilesError::Stage { path, source } => {
            format!("{}: {source}; no table changed", path.display())
        }
        ReplaceFilesError::Refused {
            path,
            source,
            undated,
        } => format!(
            "{}: {source}; every table has its old text{}",
            path.display(),
            stale_database(undated)
        ),
        ReplaceFilesError::Undated { path, source } => format!(
            "{}: {source}; every table has its new text{}",
            path.display(),
            stale_database(std::slice::from_ref(path))
        ),
        ReplaceFilesError::Torn {
            path,
            source,
            changed,
            ..
        } => {
            let moves: Vec<String> = changed
                .iter()
                .map(|path| format!("{} to {}", old_text_path(path).display(), path.display()))
                .collect();
            // A moved file keeps its time, so each changed table can look older than ref.db.
            format!(
                "{}: {source}; the tables disagree, because some keep their new text. Before the \
                 next command, move the old text back: {}{}",
                path.display(),
                moves.join(", "),
                stale_database(changed)
            )
        }
    }
}

fn old_texts(paths: &[PathBuf]) -> String {
    let old: Vec<String> = paths
        .iter()
        .map(|path| old_text_path(path).display().to_string())
        .collect();
    old.join(", ")
}

/// What the operator does about `undated`, the tables that have an old time.
///
/// The next query cannot tell that such a table is newer than ref.db.
fn stale_database(undated: &[PathBuf]) -> &'static str {
    if undated.is_empty() {
        ""
    } else {
        ". ref.db can keep other text. Delete docs/reference/ref.db before the next query"
    }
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
            path: table_path(&reference.join("facts"), table),
            old,
            new,
        })
        .collect();
    replace_files(&writes)?;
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

fn archive_names(reference: &Path) -> Result<ArchiveNames, FactTablesError> {
    Ok(ArchiveNames::from_tables(
        &read_table(&reference.join("lv1"), &HYPERCALL)?,
        &read_table(&reference.join("lv2"), &PRESENCE)?,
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
    /// Reads the tables, unless an earlier change left the old text of one.
    ///
    /// The tables can disagree then, and the row rules do not always show it.
    fn read(reference: &Path) -> Result<Self, FactTablesError> {
        let (facts, lv2) = (reference.join("facts"), reference.join("lv2"));
        let tables =
            [&TAG, &FACT, &FACT_CITATION, &FACT_TAG].map(|table| table_path(&facts, table));
        refuse_kept_old_texts(tables.iter().map(PathBuf::as_path))?;
        Ok(Self {
            firmware: read_text(&lv2, &FIRMWARE)?,
            tag: read_text(&facts, &TAG)?,
            fact: read_text(&facts, &FACT)?,
            fact_citation: read_text(&facts, &FACT_CITATION)?,
            fact_tag: read_text(&facts, &FACT_TAG)?,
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

#[cfg(test)]
#[path = "tests/tables_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/old_text_tests.rs"]
mod old_text_tests;
