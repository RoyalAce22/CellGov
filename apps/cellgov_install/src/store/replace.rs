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

/// Why [`replace_files`] or [`refuse_kept_old_texts`] failed.
#[derive(Debug, thiserror::Error)]
pub enum ReplaceFilesError {
    /// An earlier change left the old text of these files. No file changed.
    #[error(
        "an earlier change left the old text of: {}; no file changed",
        names(paths)
    )]
    OldTextKept {
        /// The files with an old text at their [`old_text_path`].
        paths: Vec<PathBuf>,
    },
    /// Every file has its new text, but the host did not delete these old texts.
    /// [`refuse_kept_old_texts`] refuses the next change until they are gone.
    #[error(
        "{source}; every file has its new text, but the old text stays of: {}",
        names(paths)
    )]
    OldTextStays {
        /// The files with an old text at their [`old_text_path`].
        paths: Vec<PathBuf>,
        /// The refusal for the first one.
        #[source]
        source: RenameRefused,
    },
    /// The host did not tell whether an earlier change left an old text, or a
    /// text did not reach the disk. No file changed.
    #[error("{}: {source}; no file changed", path.display())]
    Stage {
        /// The file whose text it is.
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
    /// The old text of each changed file stays at its [`old_text_path`].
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
/// Every new text and every old text reaches the disk before the first file changes,
/// as `<file>.new` and `<file>.old`. Each replaced file gets the time of its rename.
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
    refuse_kept_old_texts(changes.iter().map(|change| change.path.as_path()))?;
    let replaced = stage_all(changes).and_then(|staged| {
        let (new, old): (Vec<File>, Vec<File>) =
            staged.into_iter().map(|file| (file.new, file.old)).unzip();
        let mut undated: Vec<(PathBuf, io::Error)> = Vec::new();
        // Each pass closes its new file. Win32 can refuse to rename an old text onto an open file.
        for (index, (change, file)) in changes.iter().zip(new).enumerate() {
            if let Err(source) = rename(&staged_path(&change.path), &change.path) {
                let undated = undated.into_iter().map(|(path, _)| path).collect();
                let restored = restore(
                    changes[..index].iter().zip(&old),
                    undated,
                    &mut rename,
                    &mut date,
                );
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
    let kept: &[PathBuf] = match &replaced {
        Err(ReplaceFilesError::Torn { changed, .. }) => changed,
        _ => &[],
    };
    let mut stays: Vec<(PathBuf, RenameRefused)> = Vec::new();
    for FileChange { path, .. } in changes {
        let (staged, old) = (staged_path(path), old_text_path(path));
        // A restore renames the old text away.
        if !kept.contains(path) && !matches!(old.try_exists(), Ok(false)) {
            // The rename outwaits a handle on the old text, and a delete does not.
            if let Err(source) = rename(&old, &staged) {
                stays.push((path.clone(), source));
            }
        }
        // A later change writes over a staged file that stays.
        let _ = fs::remove_file(staged);
    }
    // If the change failed, return its error. The next change names an old text that stays.
    replaced?;
    let (paths, errors): (Vec<PathBuf>, Vec<RenameRefused>) = stays.into_iter().unzip();
    match errors.into_iter().next() {
        Some(source) => Err(ReplaceFilesError::OldTextStays { paths, source }),
        None => Ok(()),
    }
}

/// Refuses while an earlier change has the old text of one of `paths` on the disk.
///
/// A new change writes over that text. The files of a set can also disagree
/// while an old text stays, so a caller that changes only some of them gives
/// the paths of the whole set.
///
/// # Errors
///
/// Returns [`ReplaceFilesError::OldTextKept`] with every such file, or
/// [`ReplaceFilesError::Stage`] if the host does not tell.
pub fn refuse_kept_old_texts<'a>(
    paths: impl IntoIterator<Item = &'a Path>,
) -> Result<(), ReplaceFilesError> {
    let mut kept = Vec::new();
    for path in paths {
        let path = path.to_path_buf();
        match old_text_path(&path).try_exists() {
            Ok(false) => {}
            Ok(true) => kept.push(path),
            Err(source) => return Err(ReplaceFilesError::Stage { path, source }),
        }
    }
    if kept.is_empty() {
        Ok(())
    } else {
        Err(ReplaceFilesError::OldTextKept { paths: kept })
    }
}

fn staged_path(path: &Path) -> PathBuf {
    with_suffix(path, ".new")
}

/// The file beside `path` that has its old text while a set of files changes.
pub fn old_text_path(path: &Path) -> PathBuf {
    with_suffix(path, ".old")
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = OsString::from(path);
    name.push(suffix);
    PathBuf::from(name)
}

/// The two texts of one file, on the disk under their own names.
struct Staged {
    new: File,
    old: File,
}

fn stage(path: &Path, text: &str) -> io::Result<File> {
    let mut file = File::create(path)?;
    file.write_all(text.as_bytes())?;
    file.sync_all()?;
    Ok(file)
}

/// Stages an old text under the staged name, and then gives it its own name.
///
/// A process that stops here leaves the whole old text at [`old_text_path`], or none.
fn stage_old(path: &Path, text: &str) -> io::Result<File> {
    let staged = staged_path(path);
    let file = stage(&staged, text)?;
    rename_with_retry(&staged, &old_text_path(path)).map_err(io::Error::other)?;
    Ok(file)
}

fn stage_all(changes: &[FileChange<'_>]) -> Result<Vec<Staged>, ReplaceFilesError> {
    let both = |change: &FileChange<'_>| {
        // The old text comes first, because it uses the staged name for a moment.
        let old = stage_old(&change.path, change.old)?;
        let new = stage(&staged_path(&change.path), change.new)?;
        Ok(Staged { new, old })
    };
    changes
        .iter()
        .map(|change| {
            both(change).map_err(|source| ReplaceFilesError::Stage {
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
/// `undated` lists the files that did not get the time of their first rename. A
/// file that keeps its new text stays in the list. A restored file leaves the
/// list, unless it does not get a new time.
fn restore<'a>(
    replaced: impl Iterator<Item = (&'a FileChange<'a>, &'a File)>,
    mut undated: Vec<PathBuf>,
    rename: &mut impl FnMut(&Path, &Path) -> Result<(), RenameRefused>,
    date: &mut impl FnMut(&File) -> io::Result<()>,
) -> Restored {
    let mut changed = Vec::new();
    for (FileChange { path, .. }, old) in replaced {
        if rename(&old_text_path(path), path).is_err() {
            changed.push(path.clone());
            continue;
        }
        undated.retain(|other| other != path);
        if date(old).is_err() {
            undated.push(path.clone());
        }
    }
    Restored { changed, undated }
}

#[cfg(test)]
#[path = "tests/replace_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/replace_old_text_tests.rs"]
mod old_text_tests;
