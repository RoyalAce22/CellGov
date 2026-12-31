//! Compresses the logs of the runs that ended before the last one, and reads a
//! log in either form.

use std::fs::File;
use std::io::{self, BufReader, Read};
use std::path::{Path, PathBuf};

use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use flate2::Compression;

use super::folder::{
    ended_runs, gzip_part_end, is_log_file, remove_gzip_parts, remove_if_there, RunFolder, GZIP,
};

/// The most bytes of a log that stays plain. Ten runs of such logs take less
/// than 2 MB, and a plain log is easier to open.
const PLAIN_BYTES: u64 = 64 << 10;

/// The size of one read in [`check`].
const CHUNK: usize = 64 << 10;

/// Compresses each log of more than [`PLAIN_BYTES`] in the ended runs of
/// `log_dir`. The newest ended run stays plain, because it is the one that
/// people open.
///
/// A kill of the process at any time leaves a readable copy of each log, and
/// the next boot finishes the work.
///
/// # Errors
///
/// Returns the host's error if it does not list `log_dir`, or else its first
/// refusal. It still compresses the logs of the other runs.
pub(super) fn compress_old_runs(log_dir: &Path) -> io::Result<()> {
    let (mut runs, mut first) = ended_runs(log_dir)?;
    runs.pop();
    for run in runs {
        first = first.and(if_there(compress_run(&run)));
    }
    first
}

fn compress_run(run: &Path) -> io::Result<()> {
    if large_logs(run)?.is_empty() {
        return Ok(());
    }
    // Another boot can compress this run or remove it.
    let Some(_claim) = RunFolder::claim(run)? else {
        return Ok(());
    };
    let removed = remove_gzip_parts(run);
    removed.and(compress_each(&large_logs(run)?))
}

/// Compresses each of `logs`.
///
/// # Errors
///
/// Returns the host's first refusal. It still compresses the other logs. A log
/// that is not there is no refusal, because another boot can remove it.
fn compress_each(logs: &[PathBuf]) -> io::Result<()> {
    let mut first = Ok(());
    for log in logs {
        first = first.and(if_there(compress(log, write_gzip)));
    }
    first
}

/// The plain logs of `run` with more than [`PLAIN_BYTES`].
fn large_logs(run: &Path) -> io::Result<Vec<PathBuf>> {
    let mut logs = Vec::new();
    for entry in std::fs::read_dir(run)? {
        let entry = entry?;
        let is_log = entry.file_name().to_str().is_some_and(is_log_file);
        if is_log && entry.metadata()?.len() > PLAIN_BYTES {
            logs.push(entry.path());
        }
    }
    Ok(logs)
}

/// `result`, or success if another boot removed the file or its run.
fn if_there(result: io::Result<()>) -> io::Result<()> {
    match result {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}

/// Puts the gzip file that `write` makes of `log` in the place of `log`, with
/// the name `<log>.gz`.
///
/// Two boots can do this to one log at the same time. Each one renames only a
/// file that no other boot writes to, so the gzip file is always whole.
///
/// # Errors
///
/// Returns the error of `write`, a refusal of the host, or the error of
/// [`check`] if the gzip file does not hold the log. The log then stays.
fn compress(log: &Path, write: impl Fn(&Path, &Path) -> io::Result<()>) -> io::Result<()> {
    let gzip = with_end(log, GZIP);
    let part = with_end(log, &gzip_part_end(std::process::id()));
    let written = write(log, &part)
        .and_then(|()| check(log, &part))
        .and_then(|()| std::fs::rename(&part, &gzip));
    if let Err(error) = written {
        // The caller gets the first refusal.
        let _ = remove_if_there(&part);
        return Err(error);
    }
    std::fs::remove_file(log)
}

fn with_end(path: &Path, end: &str) -> PathBuf {
    let mut path = path.as_os_str().to_owned();
    path.push(end);
    path.into()
}

/// Writes the bytes of `log` to the gzip file `gzip`, and waits until the disk
/// has them.
fn write_gzip(log: &Path, gzip: &Path) -> io::Result<()> {
    let mut encoder = GzEncoder::new(File::create(gzip)?, Compression::default());
    io::copy(&mut File::open(log)?, &mut encoder)?;
    encoder.finish()?.sync_all()
}

/// The bytes of `log`, also if a boot put a gzip file in its place.
///
/// # Errors
///
/// Returns the host's error if it reads neither file, or an error if the gzip
/// file is damaged.
pub(super) fn read_log(log: &Path) -> io::Result<Vec<u8>> {
    match std::fs::read(log) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        bytes => return bytes,
    }
    let gzip = BufReader::new(File::open(with_end(log, GZIP))?);
    let mut bytes = Vec::new();
    GzDecoder::new(gzip).read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// Compares the contents of `gzip` with `log`.
///
/// # Errors
///
/// Returns an error if the host refuses a read, or if `gzip` does not hold the
/// bytes of `log`.
fn check(log: &Path, gzip: &Path) -> io::Result<()> {
    let mut log = File::open(log)?;
    let mut copy = GzDecoder::new(BufReader::new(File::open(gzip)?));
    let differs = || io::Error::new(io::ErrorKind::InvalidData, "the compressed copy differs");
    let (mut expected, mut found) = (vec![0; CHUNK], vec![0; CHUNK]);
    loop {
        let count = log.read(&mut expected)?;
        if count == 0 {
            let more = copy.read(&mut found)?;
            return if more == 0 { Ok(()) } else { Err(differs()) };
        }
        copy.read_exact(&mut found[..count])?;
        if found[..count] != expected[..count] {
            return Err(differs());
        }
    }
}

#[cfg(test)]
#[path = "tests/compress_tests.rs"]
mod tests;
