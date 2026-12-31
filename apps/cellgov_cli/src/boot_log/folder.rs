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

/// The fewest digits of the offset in the name of an end file. With them, the
/// names sort by the offset up to 1 TB.
const OFFSET_DIGITS: usize = 12;

/// The name of the end file of the log `name` whose first byte is at `offset`
/// of that log.
pub(super) fn end_file(name: &str, offset: u64) -> String {
    let stem = name.strip_suffix(".log").unwrap_or(name);
    format!("{stem}.end-{offset:0width$}.log", width = OFFSET_DIGITS)
}

/// Whether [`end_file`] gives `name` to an end file of a run.
fn is_end_file(name: &str) -> bool {
    let offset = name
        .strip_suffix(".log")
        .and_then(|name| name.split_once(".end-"))
        .and_then(|(_, offset)| offset.parse().ok());
    let mut logs = [TTY_FILE, REPORT_FILE].into_iter();
    offset.is_some_and(|offset| logs.any(|log| end_file(log, offset) == name))
}

/// The most characters of the label in the name of a run folder.
const LABEL_LENGTH: usize = 40;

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
    /// and `log_dir` if it is not there. `label` comes from [`run_label`].
    ///
    /// # Errors
    ///
    /// Returns the host's error if it refuses the folder or its lock.
    pub(super) fn create(
        log_dir: &Path,
        now: SystemTime,
        label: &str,
        pid: u32,
    ) -> io::Result<Self> {
        std::fs::create_dir_all(log_dir)?;
        let path = log_dir.join(run_name(now, label, pid));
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

/// The label of a run in its folder name: what it boots, and the version of
/// the firmware. A name from a manifest cannot add a separator to it.
pub(super) fn run_label(id: &str, firmware: &str) -> String {
    // Both parts are ASCII, so each cut is at a character.
    let mut firmware = format!("-fw{}", name_part(firmware));
    firmware.truncate(LABEL_LENGTH / 2);
    let mut label = name_part(id);
    label.truncate(LABEL_LENGTH - firmware.len());
    label + &firmware
}

/// `text` with one `_` in place of each run of characters that a label cannot
/// have.
fn name_part(text: &str) -> String {
    let mut part = String::new();
    for c in text.chars() {
        if is_label_char(c) {
            part.push(c);
        } else if !part.ends_with('_') {
            part.push('_');
        }
    }
    part
}

fn is_label_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || "._-".contains(c)
}

/// The folder name of a run with `label` from [`run_label`]. The names sort by
/// the start of the runs, and two runs that start together have different
/// process ids.
fn run_name(now: SystemTime, label: &str, pid: u32) -> String {
    // ISO 8601 basic form. A Windows file name cannot have a colon.
    let start = utc_text(now).replace(['-', ':'], "");
    format!("{start}-{label}-p{pid}")
}

/// The digits of `time`, a UTC time to the millisecond in any form. They sort
/// as the times do.
fn time_digits(time: &str) -> String {
    time.chars().filter(char::is_ascii_digit).collect()
}

/// The [`time_digits`] of the start of the run with the folder name `name`, or
/// `None` if no boot gives such a name. An older CellGov wrote names such as
/// `20261225-203718-454-p44804`.
fn run_start(name: &str) -> Option<String> {
    const TIME: &str = "00000000T000000.000Z";
    const OLD_TIME: &str = "00000000-000000-000";
    let (start, pid) = name.rsplit_once("-p")?;
    if pid.is_empty() || !pid.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let has_form = |time: &str, form: &str| time.replace(|c: char| c.is_ascii_digit(), "0") == form;
    if has_form(start, OLD_TIME) {
        return Some(time_digits(start));
    }
    let (time, label) = start.split_at_checked(TIME.len())?;
    let label = label.strip_prefix('-')?;
    let is_label = (1..=LABEL_LENGTH).contains(&label.len()) && label.chars().all(is_label_char);
    (has_form(time, TIME) && is_label).then(|| time_digits(time))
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
        let start = entry.file_name().to_str().and_then(run_start);
        // A link is no directory here, so its target stays.
        if let (true, Some(start)) = (entry.file_type()?.is_dir(), start) {
            runs.push((start, entry.path()));
        }
    }
    runs.sort();
    let old = runs.len().saturating_sub(kept);
    let limit = now.checked_sub(START_LIMIT).unwrap_or(UNIX_EPOCH);
    let limit = time_digits(&utc_text(limit));
    let mut first = Ok(());
    for (start, run) in &runs[..old] {
        let removed = match has_ended(run, *start >= limit) {
            Ok(true) => remove_run(run),
            Ok(false) => Ok(()),
            Err(error) => Err(error),
        };
        first = first.and(removed);
    }
    first
}

/// The end files in the folder `run`, or none if it is not there.
fn end_files(run: &Path) -> io::Result<Vec<PathBuf>> {
    let entries = match std::fs::read_dir(run) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        entries => entries?,
    };
    let mut ends = Vec::new();
    for entry in entries {
        let entry = entry?;
        if entry.file_name().to_str().is_some_and(is_end_file) {
            ends.push(entry.path());
        }
    }
    Ok(ends)
}

/// Removes the file at `path`, if it is there.
///
/// # Errors
///
/// Returns the host's error if it does not remove the file.
pub(super) fn remove_if_there(path: &Path) -> io::Result<()> {
    match std::fs::remove_file(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        removed => removed,
    }
}

fn remove_run(run: &Path) -> io::Result<()> {
    // The logs go last. A young folder with no log counts as a boot that
    // starts. If the logs went first and the removal then stopped, the folder
    // would stay for a day.
    remove_if_there(&run.join(LOCK_FILE))?;
    for end in end_files(run)? {
        remove_if_there(&end)?;
    }
    for name in [TTY_FILE, REPORT_FILE] {
        remove_if_there(&run.join(name))?;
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
