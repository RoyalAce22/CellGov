//! The folder of each run, and the removal of old ones.

use std::collections::BTreeMap;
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

/// The end of the name of a compressed log.
pub(crate) const GZIP: &str = ".gz";
/// The end of the name of a file that a boot has not finished yet.
const PART: &str = ".part";

/// The file of the log folder that names the newest run.
pub(super) const LATEST_FILE: &str = "latest.txt";

/// Whether a run has a plain log with the name `name`: a first file or an end
/// file.
pub(super) fn is_log_file(name: &str) -> bool {
    [TTY_FILE, REPORT_FILE].contains(&name) || is_end_file(name)
}

/// The end of the name of the file in which the process `pid` compresses a log,
/// after the name of the log. Each process has its own file, because the lock
/// of a run can let two processes in. See [`RunFolder::claim`].
pub(super) fn gzip_part_end(pid: u32) -> String {
    format!(".p{pid}{GZIP}{PART}")
}

/// Whether [`gzip_part_end`] ends `name`, after the name of a log.
fn is_gzip_part(name: &str) -> bool {
    let log_and_pid = name
        .strip_suffix(PART)
        .and_then(|name| name.strip_suffix(GZIP))
        .and_then(|name| name.rsplit_once(".p"));
    log_and_pid.is_some_and(|(log, pid)| {
        is_log_file(log) && !pid.is_empty() && pid.bytes().all(|b| b.is_ascii_digit())
    })
}

/// Whether a boot gives the name `name` to a file in a run folder.
fn is_run_file(name: &str) -> bool {
    name.strip_suffix(PART) == Some(LATEST_FILE)
        || name == LOCK_FILE
        || is_log_file(name.strip_suffix(GZIP).unwrap_or(name))
        || is_gzip_part(name)
}

/// Whether [`end_file`] gives `name` to an end file of a run.
fn is_end_file(name: &str) -> bool {
    let mut logs = [TTY_FILE, REPORT_FILE].into_iter();
    end_offset(name).is_some_and(|offset| logs.any(|log| end_file(log, offset) == name))
}

/// The number in `name`, if `name` can be the name of an end file.
fn end_offset(name: &str) -> Option<u64> {
    let (_, offset) = name.strip_suffix(".log")?.split_once(".end-")?;
    offset.parse().ok()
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

    /// Takes the lock of the ended run in the folder `path`. The result is
    /// `None` if another process holds the lock.
    ///
    /// The run must have a log. Without one, its boot can still start and need
    /// the lock.
    ///
    /// The lock saves work, and it does not keep each other boot out. The last
    /// holder drops the lock before it removes the file. A boot that opened the
    /// file by then gets the lock of a removed file, and the next boot creates
    /// a new file and locks that one.
    ///
    /// # Errors
    ///
    /// Returns the host's error if it refuses the lock.
    pub(super) fn claim(path: &Path) -> io::Result<Option<Self>> {
        let mut options = File::options();
        let lock = options.write(true).create(true).truncate(false);
        let lock = lock.open(path.join(LOCK_FILE))?;
        match lock.try_lock() {
            Ok(()) => Ok(Some(Self {
                path: path.to_path_buf(),
                lock: Some(lock),
            })),
            Err(TryLockError::WouldBlock) => Ok(None),
            Err(TryLockError::Error(error)) => Err(error),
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

/// The runs of `log_dir` with their [`run_start`], oldest first.
fn runs(log_dir: &Path) -> io::Result<Vec<(String, PathBuf)>> {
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
    Ok(runs)
}

/// The runs of `log_dir` that have a log and that no process writes to, oldest
/// first, and the first error of a run whose end the host does not tell. That
/// run is not in the list.
///
/// # Errors
///
/// Returns the host's error if it does not list `log_dir`.
pub(super) fn ended_runs(log_dir: &Path) -> io::Result<(Vec<PathBuf>, io::Result<()>)> {
    let mut ended = Vec::new();
    let mut first = Ok(());
    for (_, run) in runs(log_dir)? {
        match has_ended(&run, true) {
            Ok(true) => ended.push(run),
            Ok(false) => {}
            Err(error) => first = first.and(Err(error)),
        }
    }
    Ok((ended, first))
}

/// The run of `log_dir` that has a log and started last.
///
/// # Errors
///
/// Returns the host's error if it does not list the runs.
pub(super) fn newest_run(log_dir: &Path) -> io::Result<Option<PathBuf>> {
    for (_, run) in runs(log_dir)?.into_iter().rev() {
        if has_log(&run)? {
            return Ok(Some(run));
        }
    }
    Ok(None)
}

/// The run of `log_dir` whose folder has the name `name`.
///
/// # Errors
///
/// Returns the host's error if it does not list the runs.
pub(super) fn run_with_name(log_dir: &Path, name: &str) -> io::Result<Option<PathBuf>> {
    let mut runs = runs(log_dir)?.into_iter().map(|(_, run)| run);
    Ok(runs.find(|run| run.file_name().is_some_and(|found| found == name)))
}

/// The files of the log `log` in the folder `run`, in order. Each one has the
/// offset of its first byte in the log, and its name without [`GZIP`].
///
/// # Errors
///
/// Returns the host's error if it does not list `run`.
pub(super) fn files_of_log(run: &Path, log: &str) -> io::Result<BTreeMap<u64, PathBuf>> {
    let mut files = BTreeMap::new();
    for name in run_files(run)? {
        let name = name.strip_suffix(GZIP).unwrap_or(&name);
        let offset = match name == log {
            true => Some(0),
            false => end_offset(name).filter(|offset| end_file(log, *offset) == name),
        };
        if let Some(offset) = offset {
            files.insert(offset, run.join(name));
        }
    }
    Ok(files)
}

/// Writes the folder name of the newest run of `log_dir` that has a log to
/// [`LATEST_FILE`]. `own` is the folder of this process's run.
///
/// # Errors
///
/// Returns the host's error if it does not list the runs or refuses the file.
pub(super) fn point_to_newest(log_dir: &Path, own: &Path) -> io::Result<()> {
    let part = own.join(format!("{LATEST_FILE}{PART}"));
    let mut named = None;
    // A boot that starts at the same time can write the file between the list
    // and the write here. So this ends only when a list after the write gives
    // the same run.
    loop {
        let newest = newest_run(log_dir)?;
        let newest = newest.and_then(|run| run.file_name().map(|name| name.to_os_string()));
        let Some(name) = newest.filter(|name| named.as_ref() != Some(name)) else {
            return Ok(());
        };
        std::fs::write(&part, format!("{}\n", name.display()))?;
        if let Err(error) = std::fs::rename(&part, log_dir.join(LATEST_FILE)) {
            // The caller gets the refusal of the pointer.
            let _ = remove_if_there(&part);
            return Err(error);
        }
        named = Some(name);
    }
}

/// Whether the run in the folder `path` has the first file of a log, plain or
/// compressed.
fn has_log(path: &Path) -> io::Result<bool> {
    for name in [TTY_FILE, REPORT_FILE] {
        // The plain file goes only after the compressed one is there.
        for end in ["", GZIP] {
            if path.join(format!("{name}{end}")).try_exists()? {
                return Ok(true);
            }
        }
    }
    Ok(false)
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
    if may_start && !has_log(path)? {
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
    let runs = runs(log_dir)?;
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

/// The names of the files that a boot wrote to the folder `run`, or none if it
/// is not there.
fn run_files(run: &Path) -> io::Result<Vec<String>> {
    let entries = match std::fs::read_dir(run) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        entries => entries?,
    };
    let mut names = Vec::new();
    for entry in entries {
        let name = entry?.file_name();
        names.extend(
            name.to_str()
                .filter(|name| is_run_file(name))
                .map(str::to_string),
        );
    }
    Ok(names)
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

/// Removes the files that a killed boot left in the folder `run` when it
/// compressed a log.
///
/// # Errors
///
/// Returns the host's error if it does not list `run` or remove a file.
pub(super) fn remove_gzip_parts(run: &Path) -> io::Result<()> {
    for name in run_files(run)? {
        if is_gzip_part(&name) {
            remove_if_there(&run.join(name))?;
        }
    }
    Ok(())
}

fn remove_run(run: &Path) -> io::Result<()> {
    // The files that `has_log` looks for go last. A young folder with no log
    // counts as a boot that starts. If these files went first and the removal
    // then stopped, the folder would stay for a day.
    let mut names = run_files(run)?;
    let shows_log = |name: &String| {
        let log = name.strip_suffix(GZIP).unwrap_or(name);
        [TTY_FILE, REPORT_FILE].contains(&log)
    };
    names.sort_by_key(shows_log);
    for name in names {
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
