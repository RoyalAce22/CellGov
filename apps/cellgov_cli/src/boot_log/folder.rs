//! The folder of each run, and the removal of old ones.

use std::fs::{File, TryLockError};
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// The guest's bytes, unchanged.
pub(crate) const TTY_FILE: &str = "TTY.log";
/// The command line and each line that the command prints.
pub(crate) const REPORT_FILE: &str = "CellGov.log";
/// A boot holds a lock on this file while it runs, and removes it at its end.
/// The host drops the lock of a killed boot.
const LOCK_FILE: &str = "running.lock";

/// How many runs a new boot leaves, itself included.
pub(super) const RUNS_KEPT: usize = 10;

/// A boot has its lock and its first log well within this time of its start.
const START_LIMIT: Duration = Duration::from_secs(24 * 60 * 60);

/// The folder of one run, which no other boot removes while this lives.
#[derive(Debug)]
pub(super) struct RunFolder {
    pub(super) path: PathBuf,
    /// `None` after [`Drop`] takes it.
    lock: Option<File>,
}

impl RunFolder {
    /// Creates the folder of a run that starts at `now` in process `pid`,
    /// and `log_dir` if it is not there.
    ///
    /// # Errors
    ///
    /// Returns the host's error if it refuses the folder or its lock.
    pub(super) fn create(log_dir: &Path, now: SystemTime, pid: u32) -> io::Result<Self> {
        std::fs::create_dir_all(log_dir)?;
        let path = log_dir.join(run_name(now, pid));
        std::fs::create_dir(&path)?;
        let locked = File::create(path.join(LOCK_FILE)).and_then(|lock| {
            lock.try_lock()?;
            Ok(lock)
        });
        match locked {
            Ok(lock) => Ok(Self {
                path,
                lock: Some(lock),
            }),
            Err(error) => {
                // The caller gets the refusal of the lock.
                let _ = remove_run(&path);
                Err(error)
            }
        }
    }

    /// Removes the folder of a boot that gets no log, so that refused boots
    /// do not fill the log folder.
    pub(super) fn discard(self) {
        let path = self.path.clone();
        drop(self);
        // The caller reports why the boot gets no log.
        let _ = remove_run(&path);
    }
}

impl Drop for RunFolder {
    fn drop(&mut self) {
        // The host removes the file only after its handle closes.
        drop(self.lock.take());
        // A file that stays has no lock, so the run still counts as ended.
        let _ = std::fs::remove_file(self.path.join(LOCK_FILE));
    }
}

/// The UTC time of `now` as the year, the month, the day, the hour, the
/// minute, the second and the millisecond.
fn utc(now: SystemTime) -> [u64; 7] {
    let since = now.duration_since(UNIX_EPOCH).unwrap_or(Duration::ZERO);
    let seconds = since.as_secs();
    let (mut days, second) = (seconds / 86_400, seconds % 86_400);
    let leap =
        |year: u64| year.is_multiple_of(4) && !year.is_multiple_of(100) || year.is_multiple_of(400);
    let mut year = 1970;
    while days >= 365 + u64::from(leap(year)) {
        days -= 365 + u64::from(leap(year));
        year += 1;
    }
    let february = 28 + u64::from(leap(year));
    let mut month = 1;
    for length in [31, february, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31] {
        if days < length {
            break;
        }
        days -= length;
        month += 1;
    }
    [
        year,
        month,
        days + 1,
        second / 3600,
        second / 60 % 60,
        second % 60,
        u64::from(since.subsec_millis()),
    ]
}

/// The UTC time of `now` in the form of RFC 3339, to the millisecond.
pub(super) fn utc_text(now: SystemTime) -> String {
    let [year, month, day, hour, minute, second, milli] = utc(now);
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}.{milli:03}Z")
}

/// The folder name of a run. The names sort by the start of the runs, and two
/// runs that start together have different process ids.
fn run_name(now: SystemTime, pid: u32) -> String {
    let [year, month, day, hour, minute, second, milli] = utc(now);
    format!("{year:04}{month:02}{day:02}-{hour:02}{minute:02}{second:02}-{milli:03}-p{pid}")
}

/// Whether `name` has the form that [`run_name`] gives.
fn is_run_name(name: &str) -> bool {
    let digits = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
    let parts: Vec<&str> = name.split('-').collect();
    match parts[..] {
        [day, time, milli, pid] => {
            (day.len(), time.len(), milli.len()) == (8, 6, 3)
                && digits(day)
                && digits(time)
                && digits(milli)
                && pid.strip_prefix('p').is_some_and(digits)
        }
        _ => false,
    }
}

/// Whether the run in the folder `path` ended. `may_start` says that the run
/// is not older than [`START_LIMIT`].
///
/// # Errors
///
/// Returns the host's error if it does not tell. A boot may then still write
/// to the folder.
fn has_ended(path: &Path, may_start: bool) -> io::Result<bool> {
    // A boot locks its folder before it creates a log. A folder with no log
    // can belong to a boot that has no lock yet.
    if may_start && !path.join(TTY_FILE).try_exists()? && !path.join(REPORT_FILE).try_exists()? {
        return Ok(false);
    }
    let lock = match File::open(path.join(LOCK_FILE)) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(true),
        opened => opened?,
    };
    match lock.try_lock() {
        Ok(()) => Ok(true),
        Err(TryLockError::WouldBlock) => Ok(false),
        Err(TryLockError::Error(error)) => Err(error),
    }
}

/// Removes the oldest ended runs of `log_dir` at the time `now`, so that at
/// most `kept` runs stay besides older ones that still run.
///
/// A run with no log ended only if it started more than [`START_LIMIT`] ago
/// and no boot holds its lock.
///
/// It removes only the files that a boot writes to its run folder, and the
/// folder if it is then empty.
///
/// # Errors
///
/// Returns the host's error if it does not list `log_dir`, or else its first
/// refusal of a run. That run stays, and the other old ones still go.
pub(super) fn remove_old_runs(log_dir: &Path, kept: usize, now: SystemTime) -> io::Result<()> {
    let mut runs = Vec::new();
    for entry in std::fs::read_dir(log_dir)? {
        let entry = entry?;
        // A link is no directory here, so its target stays.
        if entry.file_type()?.is_dir() && entry.file_name().to_str().is_some_and(is_run_name) {
            runs.push(entry.path());
        }
    }
    runs.sort();
    let old = runs.len().saturating_sub(kept);
    // The names sort by the start of the runs.
    let limit = now.checked_sub(START_LIMIT).unwrap_or(UNIX_EPOCH);
    let limit = log_dir.join(run_name(limit, 0));
    let mut first = Ok(());
    for run in &runs[..old] {
        let removed = match has_ended(run, *run >= limit) {
            Ok(true) => remove_run(run),
            Ok(false) => Ok(()),
            Err(error) => Err(error),
        };
        first = first.and(removed);
    }
    first
}

fn remove_run(run: &Path) -> io::Result<()> {
    // The logs go last. A young folder with no log counts as a boot that
    // starts. If the logs went first and the removal then stopped, the folder
    // would stay for a day.
    for name in [LOCK_FILE, TTY_FILE, REPORT_FILE] {
        match std::fs::remove_file(run.join(name)) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
            _ => {}
        }
    }
    match std::fs::remove_dir(run) {
        // The folder holds a file that no boot wrote.
        Err(error) if error.kind() == io::ErrorKind::DirectoryNotEmpty => Ok(()),
        // Another boot removed the run at the same time.
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        removed => removed,
    }
}

#[cfg(test)]
#[path = "tests/folder_tests.rs"]
mod tests;
