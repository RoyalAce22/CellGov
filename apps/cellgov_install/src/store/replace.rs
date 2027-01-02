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
    #[error("{}: {source}; every file has its old text{}", path.display(), old_times(undated))]
    Refused {
        /// The file that did not change.
        path: PathBuf,
        /// The refusal.
        #[source]
        source: RenameRefused,
        /// The files that have an old modification time.
        undated: Vec<PathBuf>,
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
        "{}: {source}; these files keep their new text: {}{}",
        path.display(),
        names(changed),
        old_times(undated)
    )]
    Torn {
        /// The file that did not change.
        path: PathBuf,
        /// The refusal of its rename.
        #[source]
        source: RenameRefused,
        /// The files that keep their new text.
        changed: Vec<PathBuf>,
        /// The files that have an old modification time.
        undated: Vec<PathBuf>,
    },
}

fn names(paths: &[PathBuf]) -> String {
    let names: Vec<String> = paths
        .iter()
        .map(|path| path.display().to_string())
        .collect();
    names.join(", ")
}

fn old_times(undated: &[PathBuf]) -> String {
    if undated.is_empty() {
        String::new()
    } else {
        format!("; these files have an old time: {}", names(undated))
    }
}

/// Replaces every file, or puts the old text back.
///
/// Every new text reaches the disk under a staged name, `<file>.new`, before
/// the first rename. Each replaced file gets the time of its rename.
///
/// # Errors
///
/// Returns a [`ReplaceFilesError`] that tells which text each file holds, and
/// whether a file has an old time.
pub fn replace_files(changes: &[FileChange<'_>]) -> Result<(), ReplaceFilesError> {
    replace_files_with(
        changes,
        |from, to| rename_with_retry(from, to).map(|_| ()),
        date,
    )
}

fn replace_files_with(
    changes: &[FileChange<'_>],
    mut rename: impl FnMut(&Path, &Path) -> Result<(), RenameRefused>,
    mut date: impl FnMut(&File) -> io::Result<()>,
) -> Result<(), ReplaceFilesError> {
    let replaced = stage_all(changes).and_then(|staged| {
        let mut undated: Vec<(PathBuf, io::Error)> = Vec::new();
        for (index, (change, file)) in changes.iter().zip(staged).enumerate() {
            if let Err(source) = rename(&staged_path(&change.path), &change.path) {
                let undated = undated.into_iter().map(|(path, _)| path).collect();
                let restored = restore(&changes[..index], undated, &mut rename, &mut date);
                return Err(restored.error(&change.path, source));
            }
            if let Err(source) = date(&file) {
                undated.push((change.path.clone(), source));
            }
        }
        match undated.into_iter().next() {
            Some((path, source)) => Err(ReplaceFilesError::Undated { path, source }),
            None => Ok(()),
        }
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

/// What the files hold after [`restore`].
struct Restored {
    changed: Vec<PathBuf>,
    undated: Vec<PathBuf>,
}

impl Restored {
    /// The error for the refused rename of the file at `failed`.
    fn error(self, failed: &Path, source: RenameRefused) -> ReplaceFilesError {
        let path = failed.to_path_buf();
        let Self { changed, undated } = self;
        if changed.is_empty() {
            ReplaceFilesError::Refused {
                path,
                source,
                undated,
            }
        } else {
            ReplaceFilesError::Torn {
                path,
                source,
                changed,
                undated,
            }
        }
    }
}

/// Puts the old text back in each replaced file.
///
/// `undated` has the files that did not get the time of their first rename. A
/// file that keeps its new text stays there, and a restored file gets a new time.
fn restore(
    replaced: &[FileChange<'_>],
    mut undated: Vec<PathBuf>,
    rename: &mut impl FnMut(&Path, &Path) -> Result<(), RenameRefused>,
    date: &mut impl FnMut(&File) -> io::Result<()>,
) -> Restored {
    let mut changed = Vec::new();
    for change in replaced {
        let staged = stage(&change.path, change.old).ok();
        let Some(file) =
            staged.filter(|_| rename(&staged_path(&change.path), &change.path).is_ok())
        else {
            changed.push(change.path.clone());
            continue;
        };
        undated.retain(|path| *path != change.path);
        if date(&file).is_err() {
            undated.push(change.path.clone());
        }
    }
    Restored { changed, undated }
}

#[cfg(test)]
#[path = "tests/replace_tests.rs"]
mod tests;
