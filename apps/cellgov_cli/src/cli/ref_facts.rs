//! Reads and writes the facts tables for `cellgov dev ref facts`.

use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use cellgov_archive::{ArchiveError, Table, TableSpec, FIRMWARE, NONE};
use cellgov_facts_archive::{
    change_tables, check_tables, ArchiveNames, Change, ChangeError, FactEdit, FactsError, NewFact,
    TableChange, TableTexts, FACT, FACT_CITATION, FACT_TAG, TAG,
};
use cellgov_install::store::{rename_with_retry, RenameRefused};
use cellgov_lv1_archive::HYPERCALL;
use cellgov_lv2_archive::PRESENCE;
use cellgov_ref_db::{Cell, QueryResult};

use super::exit_codes;
use super::parse::ref_facts::{FactAddArgs, FactEditArgs, FactTableCommand, FactTagCommand};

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

/// Runs one command on the tables under `reference`.
pub(crate) fn run(
    reference: &Path,
    command: &FactTableCommand,
) -> Result<QueryResult, FactTablesError> {
    // The command reads its input first, so it never holds the lock while standard input is open.
    let change = change(command)?;
    let _lock = lock(reference)?;
    let texts = Texts::read(reference)?;
    let names = archive_names(reference)?;
    let Some(change) = change else {
        let tables = check_tables(&texts.borrow(), &names)?;
        return Ok(result(
            ["table", "rows"],
            [
                (TAG.name, tables.tags.len()),
                (FACT.name, tables.facts.len()),
                (FACT_CITATION.name, tables.citations.len()),
                (FACT_TAG.name, tables.fact_tags.len()),
            ]
            .map(|(table, rows)| [table.to_string(), rows.to_string()]),
        ));
    };
    let changed = change_tables(&texts.borrow(), &names, &change)?;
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

/// The change that the arguments describe, or `None` for `check`.
fn change(command: &FactTableCommand) -> Result<Option<Change>, FactTablesError> {
    Ok(Some(match command {
        FactTableCommand::Add(args) => Change::Add(new_fact(args)?),
        FactTableCommand::Edit(args) => Change::Edit {
            id: args.id.clone(),
            edit: fact_edit(args)?,
        },
        FactTableCommand::Withdraw { id, replaced_by } => Change::Withdraw {
            id: id.clone(),
            replaced_by: replaced_by.clone(),
        },
        FactTableCommand::Tag(FactTagCommand::Add {
            tag,
            description,
            description_file,
        }) => Change::AddTag {
            tag: tag.clone(),
            description: one_line(description.as_ref(), description_file.as_deref())?
                .unwrap_or_default(),
        },
        FactTableCommand::Check => return Ok(None),
    }))
}

fn new_fact(args: &FactAddArgs) -> Result<NewFact, FactTablesError> {
    refuse_stdin_twice(&[&args.text_file, &args.cite_file])?;
    let cell = |cell: &Option<String>| cell.clone().unwrap_or_else(|| NONE.to_string());
    Ok(NewFact {
        id: args.id.clone(),
        fw: cell(&args.fw),
        image: cell(&args.image),
        address: cell(&args.address),
        evidence: args.evidence.clone(),
        text: one_line(args.text.as_ref(), args.text_file.as_deref())?.unwrap_or_default(),
        citations: citations(&args.cite, args.cite_file.as_deref())?,
        tags: args.tag.clone(),
    })
}

fn fact_edit(args: &FactEditArgs) -> Result<FactEdit, FactTablesError> {
    refuse_stdin_twice(&[&args.text_file, &args.cite_file])?;
    Ok(FactEdit {
        fw: args.fw.clone(),
        image: args.image.clone(),
        address: args.address.clone(),
        evidence: args.evidence.clone(),
        replaced_by: args.replaced_by.clone(),
        text: one_line(args.text.as_ref(), args.text_file.as_deref())?,
        remove_citations: args.remove_cite.clone(),
        add_citations: citations(&args.cite, args.cite_file.as_deref())?,
        remove_tags: args.remove_tag.clone(),
        add_tags: args.tag.clone(),
    })
}

fn is_stdin(path: &Path) -> bool {
    path == Path::new("-")
}

fn refuse_stdin_twice(files: &[&Option<PathBuf>]) -> Result<(), FactTablesError> {
    let readers = files.iter().filter_map(|file| file.as_deref());
    if readers.filter(|file| is_stdin(file)).count() > 1 {
        return Err(FactTablesError::StdinTwice);
    }
    Ok(())
}

/// Reads a file or standard input, without its final line ending.
fn read_input(path: &Path) -> Result<String, FactTablesError> {
    let mut text = String::new();
    if is_stdin(path) {
        std::io::stdin().read_to_string(&mut text).map(|_| ())
    } else {
        File::open(path).and_then(|mut file| file.read_to_string(&mut text).map(|_| ()))
    }
    .map_err(|source| FactTablesError::Read {
        path: path.to_path_buf(),
        source,
    })?;
    if text.ends_with('\n') {
        text.pop();
        if text.ends_with('\r') {
            text.pop();
        }
    }
    Ok(text)
}

fn one_line(
    argument: Option<&String>,
    file: Option<&Path>,
) -> Result<Option<String>, FactTablesError> {
    match file {
        Some(file) => read_input(file).map(Some),
        None => Ok(argument.cloned()),
    }
}

fn citations(arguments: &[String], file: Option<&Path>) -> Result<Vec<String>, FactTablesError> {
    let mut citations = arguments.to_vec();
    if let Some(file) = file {
        let text = read_input(file)?;
        citations.extend(
            text.split('\n')
                .map(|line| line.strip_suffix('\r').unwrap_or(line).to_string()),
        );
    }
    Ok(citations)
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
#[path = "tests/ref_facts_tests.rs"]
mod tests;
