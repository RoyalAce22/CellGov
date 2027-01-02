//! Replaces a set of text files together, or puts every old text back.

use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use super::rename::{rename_with_retry, RenameRefused};

/// One file of a set that changes together.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileChange<'a> {
    /// The file.
    pub path: PathBuf,
    /// The text that the file holds.
    pub old: &'a str,
    /// The text that replaces it.
    pub new: &'a str,
}

/// Why a set of files did not change as a whole.
#[derive(Debug, thiserror::Error)]
pub enum ReplaceFilesError {
    /// A new text did not reach the disk. No file changed.
    #[error("{}: {source}; no file changed", path.display())]
    Stage {
        /// The file whose new text it is.
        path: PathBuf,
        /// The host's error.
        #[source]
        source: io::Error,
    },
    /// The host refused a rename. Every file has its old text.
    #[error("{}: {source}; every file has its old text", path.display())]
    Refused {
        /// The file that did not change.
        path: PathBuf,
        /// The refusal.
        #[source]
        source: RenameRefused,
    },
    /// Every file has its new text, but this one has an old modification time.
    #[error("{}: {source}; every file has its new text, but this one has an old time", path.display())]
    Undated {
        /// The first file with an old time.
        path: PathBuf,
        /// The host's error.
        #[source]
        source: io::Error,
    },
    /// The host refused a rename, and then refused to put an old text back.
    #[error(
        "{}: {source}; these files keep their new text: {}",
        path.display(),
        changed.iter().map(|path| path.display().to_string()).collect::<Vec<_>>().join(", ")
    )]
    Torn {
        /// The file that did not change.
        path: PathBuf,
        /// The refusal of its rename.
        #[source]
        source: RenameRefused,
        /// The files that keep their new text.
        changed: Vec<PathBuf>,
    },
}

/// Replaces every file, or puts the old text back.
///
/// Every new text reaches the disk under a staged name, `<file>.new`, before
/// the first rename. Each replaced file gets the time of its rename.
///
/// # Errors
///
/// Returns a [`ReplaceFilesError`] that tells which text each file holds.
pub fn replace_files(changes: &[FileChange<'_>]) -> Result<(), ReplaceFilesError> {
    replace_files_with(changes, |from, to| rename_with_retry(from, to).map(|_| ()))
}

fn replace_files_with(
    changes: &[FileChange<'_>],
    mut rename: impl FnMut(&Path, &Path) -> Result<(), RenameRefused>,
) -> Result<(), ReplaceFilesError> {
    let replaced = stage_all(changes).and_then(|staged| {
        let mut undated = None;
        for (index, (change, file)) in changes.iter().zip(staged).enumerate() {
            if let Err(source) = rename(&staged_path(&change.path), &change.path) {
                return Err(restore(
                    &changes[..index],
                    &change.path,
                    source,
                    &mut rename,
                ));
            }
            if let Err(source) = date(&file) {
                undated.get_or_insert(ReplaceFilesError::Undated {
                    path: change.path.clone(),
                    source,
                });
            }
        }
        undated.map_or(Ok(()), Err)
    });
    if replaced.is_err() {
        for change in changes {
            // The staged file is absent when its rename landed.
            let _ = fs::remove_file(staged_path(&change.path));
        }
    }
    replaced
}

fn staged_path(path: &Path) -> PathBuf {
    let mut staged = OsString::from(path);
    staged.push(".new");
    PathBuf::from(staged)
}

fn stage(path: &Path, text: &str) -> io::Result<File> {
    let mut file = File::create(staged_path(path))?;
    file.write_all(text.as_bytes())?;
    file.sync_all()?;
    Ok(file)
}

fn stage_all(changes: &[FileChange<'_>]) -> Result<Vec<File>, ReplaceFilesError> {
    changes
        .iter()
        .map(|change| {
            stage(&change.path, change.new).map_err(|source| ReplaceFilesError::Stage {
                path: change.path.clone(),
                source,
            })
        })
        .collect()
}

/// Gives a renamed file the current time.
///
/// A rename keeps the time of the staging, and its retries can take seconds.
/// A reader that compares times would take the new file for an older one.
fn date(file: &File) -> io::Result<()> {
    file.set_modified(SystemTime::now())
}

/// Puts the old text back in each replaced file and returns the error for the failed rename.
fn restore(
    replaced: &[FileChange<'_>],
    failed: &Path,
    source: RenameRefused,
    rename: &mut impl FnMut(&Path, &Path) -> Result<(), RenameRefused>,
) -> ReplaceFilesError {
    let path = failed.to_path_buf();
    let changed: Vec<PathBuf> = replaced
        .iter()
        .filter(|change| {
            let Ok(file) = stage(&change.path, change.old) else {
                return true;
            };
            if rename(&staged_path(&change.path), &change.path).is_err() {
                return true;
            }
            // The file has its old text whether or not this works, and the call fails.
            let _ = date(&file);
            false
        })
        .map(|change| change.path.clone())
        .collect();
    if changed.is_empty() {
        ReplaceFilesError::Refused { path, source }
    } else {
        ReplaceFilesError::Torn {
            path,
            source,
            changed,
        }
    }
}

#[cfg(test)]
#[path = "tests/replace_tests.rs"]
mod tests;
