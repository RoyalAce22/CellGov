//! Puts the log files of a run into one file for another person.

use std::collections::BTreeMap;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};

use flate2::write::GzEncoder;
use flate2::Compression;

use crate::folder::{newest_run, run_with_name, shared_files, GZIP};

/// The log files of one run.
#[derive(Debug)]
pub struct Bundle {
    /// The folder name of the run.
    pub run: String,
    /// A `.tar.gz` file with a folder of that name, which has the files.
    pub bytes: Vec<u8>,
}

/// Why there is no bundle.
#[derive(Debug, thiserror::Error)]
pub enum ShareError {
    /// The log folder has no run.
    #[error("no boot has a log in {}", log_dir.display())]
    NoRun {
        /// The log folder.
        log_dir: PathBuf,
    },
    /// The log folder has no run with the name.
    #[error("no run has the name {run} in {}", log_dir.display())]
    UnknownRun {
        /// The name that no run has.
        run: String,
        /// The log folder.
        log_dir: PathBuf,
    },
    /// The run has none of the files, for example because an older CellGov
    /// wrote its log.
    #[error("the run {run} has no log of this format")]
    NoLog {
        /// The folder name of the run.
        run: String,
    },
    /// The host refused a read.
    #[error("read {}: {source}", path.display())]
    Read {
        /// The file or the folder.
        path: PathBuf,
        /// The refusal of the host.
        #[source]
        source: io::Error,
    },
    /// The bundle does not take a file.
    #[error("bundle {name}: {source}")]
    Bundle {
        /// The name of the file.
        name: String,
        /// The reason.
        #[source]
        source: io::Error,
    },
}

/// `result` with the path that the host refused.
fn at<T>(path: &Path, result: io::Result<T>) -> Result<T, ShareError> {
    result.map_err(|source| ShareError::Read {
        path: path.to_path_buf(),
        source,
    })
}

/// Bundles the log files of the run with the folder name `run` in `log_dir`, or
/// of the newest run. The files keep their bytes. The bundle leaves out
/// [`MEMORY_FILE`](crate::MEMORY_FILE).
///
/// # Errors
///
/// Returns a [`ShareError`] in these cases:
///
/// - There is no such run, or it has none of the files.
/// - The host does not read a file.
/// - The name or the size of a file does not fit in the bundle.
pub fn share(log_dir: &Path, run: Option<&str>) -> Result<Bundle, ShareError> {
    let folder = find_run(log_dir, run)?;
    let run = folder.file_name().unwrap_or_default().display().to_string();
    let mut files = BTreeMap::new();
    for name in at(&folder, shared_files(&folder))? {
        let (name, bytes) = read(&folder, name)?;
        files.insert(name, bytes);
    }
    if files.is_empty() {
        return Err(ShareError::NoLog { run });
    }
    let mut out = GzEncoder::new(Vec::new(), Compression::default());
    let mut bundled = Ok(());
    for (name, bytes) in files {
        let added = add_file(&mut out, &run, &name, &bytes);
        bundled = bundled.and(added.map_err(|source| ShareError::Bundle { name, source }));
    }
    bundled?;
    // Two empty blocks end an archive.
    let ended = out.write_all(&[0; 2 * BLOCK]).and_then(|()| out.finish());
    let bytes = ended.map_err(|source| ShareError::Bundle {
        name: run.clone(),
        source,
    })?;
    Ok(Bundle { run, bytes })
}

/// The name and the bytes of the file `name` in `folder`. A boot can compress
/// it after the list of the files.
fn read(folder: &Path, name: String) -> Result<(String, Vec<u8>), ShareError> {
    let path = folder.join(&name);
    match std::fs::read(&path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound && !name.ends_with(GZIP) => {
            let name = name + GZIP;
            let path = folder.join(&name);
            let bytes = at(&path, std::fs::read(&path))?;
            Ok((name, bytes))
        }
        bytes => Ok((name, at(&path, bytes)?)),
    }
}

fn find_run(log_dir: &Path, run: Option<&str>) -> Result<PathBuf, ShareError> {
    let found = match run {
        Some(name) => run_with_name(log_dir, name),
        None => newest_run(log_dir),
    };
    let found = match found {
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        found => at(log_dir, found)?,
    };
    let log_dir = log_dir.to_path_buf();
    found.ok_or_else(|| match run {
        Some(run) => ShareError::UnknownRun {
            run: run.to_string(),
            log_dir,
        },
        None => ShareError::NoRun { log_dir },
    })
}

/// The size of a block of a tar archive.
const BLOCK: usize = 512;

/// Adds the file `name` of the folder `folder` to the tar archive `out`.
///
/// # Errors
///
/// Returns an error if a field of the header has no room for its value.
fn add_file(out: &mut impl io::Write, folder: &str, name: &str, bytes: &[u8]) -> io::Result<()> {
    out.write_all(&header(folder, name, bytes.len())?)?;
    out.write_all(bytes)?;
    let rest = bytes.len().next_multiple_of(BLOCK) - bytes.len();
    out.write_all(&vec![0; rest])
}

/// The `ustar` header of POSIX for a plain file of `size` bytes.
fn header(folder: &str, name: &str, size: usize) -> io::Result<[u8; BLOCK]> {
    let mut header = [0; BLOCK];
    let size = format!("{size:011o}");
    // The offset and the size of each field, and its value.
    let fields: [(usize, usize, &str); 9] = [
        (0, 100, name),
        (100, 8, "0000644"),
        (108, 8, "0000000"),
        (116, 8, "0000000"),
        (124, 12, &size),
        // The time of the last change.
        (136, 12, "00000000000"),
        (156, 1, "0"),
        (257, 8, "ustar\x0000"),
        (345, 155, folder),
    ];
    for (at, room, value) in fields {
        if value.len() > room {
            return Err(io::Error::other(format!("{value:?} is too long")));
        }
        header[at..at + value.len()].copy_from_slice(value.as_bytes());
    }
    // The sum counts its own field as spaces.
    let sum: u32 = header.iter().map(|b| u32::from(*b)).sum::<u32>() + 8 * u32::from(b' ');
    header[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
    Ok(header)
}

#[cfg(test)]
#[path = "tests/share_tests.rs"]
mod tests;
