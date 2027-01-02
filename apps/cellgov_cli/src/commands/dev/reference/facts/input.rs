//! The arguments, files and standard input that the commands on the facts tables read.

use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

use super::tables::FactTablesError;

pub(super) fn evidence() -> clap::builder::PossibleValuesParser {
    clap::builder::PossibleValuesParser::new(cellgov_facts_archive::EVIDENCE.iter().copied())
}

fn is_stdin(path: &Path) -> bool {
    path == Path::new("-")
}

pub(super) fn refuse_stdin_twice(files: &[&Option<PathBuf>]) -> Result<(), FactTablesError> {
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

pub(super) fn one_line(
    argument: Option<&String>,
    file: Option<&Path>,
) -> Result<Option<String>, FactTablesError> {
    match file {
        Some(file) => read_input(file).map(Some),
        None => Ok(argument.cloned()),
    }
}

pub(super) fn citations(
    arguments: &[String],
    file: Option<&Path>,
) -> Result<Vec<String>, FactTablesError> {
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
