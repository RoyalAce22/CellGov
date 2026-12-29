//! Copies each line that the command prints to the log of its boot.

use std::path::Path;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::SystemTime;

use cellgov_boot::GuestStream;

use super::capped::{CappedFile, Report, Wrote, FILE_BYTES};
use super::folder::{remove_old_runs, utc_text, RunFolder, REPORT_FILE, RUNS_KEPT, TTY_FILE};
use super::mask::Mask;
use crate::guest_output::{GuestOutputError, GuestReceiver};

/// `std::println!`, with a copy of the line in the log of the boot.
macro_rules! println {
    () => {
        $crate::boot_log::out_line("")
    };
    ($($arg:tt)*) => {
        $crate::boot_log::out_line(&::std::format!($($arg)*))
    };
}

/// `std::eprintln!`, with a copy of the line in the log of the boot.
macro_rules! eprintln {
    () => {
        $crate::boot_log::err_line("")
    };
    ($($arg:tt)*) => {
        $crate::boot_log::err_line(&::std::format!($($arg)*))
    };
}

/// Prints `line` on stdout and copies it.
pub(crate) fn out_line(line: &str) {
    std::println!("{line}");
    copy(line);
}

/// Prints `line` on stderr and copies it.
pub(crate) fn err_line(line: &str) {
    std::eprintln!("{line}");
    copy(line);
}

/// Prints a warning about the log on stderr.
///
/// `std::eprintln!` panics on a closed stderr, and a refused log must not
/// stop the boot.
#[cfg(not(test))]
fn show_warning(line: &str) {
    use std::io::Write as _;
    let _ = crate::guest_output::host_stderr().write_all(std::format!("{line}\n").as_bytes());
}

/// Prints a warning where the test harness captures it.
#[cfg(test)]
fn show_warning(line: &str) {
    std::eprintln!("{line}");
}

/// Prints a warning about the log on stderr and copies it.
fn warn(line: &str) {
    show_warning(line);
    copy(line);
}

/// The log of the one boot that a process runs.
#[derive(Debug)]
enum Lines {
    /// The command writes no log.
    Off,
    /// The boot is not certain yet. Its lines wait for [`open`].
    Held(Vec<String>),
    Open {
        report: Report,
        mask: Mask,
        /// Drops after `report`, so that the run counts as ended only after the
        /// report file closes.
        _folder: RunFolder,
    },
}

static LINES: Mutex<Lines> = Mutex::new(Lines::Off);

fn lines() -> MutexGuard<'static, Lines> {
    LINES.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Keeps the lines from here on for a log that [`open`] starts.
pub(crate) fn hold() {
    *lines() = Lines::Held(Vec::new());
    cellgov_terminal::progress::copy_plain_lines(copy);
}

/// Copies `line` to the log with its host paths and console identifiers
/// masked, or does nothing in a command with no log.
pub(crate) fn copy(line: &str) {
    let refused = match &mut *lines() {
        Lines::Off => Ok(()),
        Lines::Held(held) => {
            held.push(line.to_string());
            Ok(())
        }
        Lines::Open { report, mask, .. } => report.line(&mask.line(line)),
    };
    if let Err(error) = refused {
        // The report took its last line, so the warning goes only to stderr.
        show_warning(&format!(
            "boot log: {REPORT_FILE}: {error}; the boot goes on without it"
        ));
    }
}

/// Starts the log of a boot in `log_dir`, if [`hold`] ran. The report starts
/// with the version, the start time, the command line and `header`, and the
/// held lines follow, each through the mask of [`copy`]. `store` encloses the
/// PS3 VFS root. The result takes the guest's text.
///
/// A refusal of the host gives a warning, and the boot gets no log.
pub(crate) fn open(log_dir: &Path, store: &Path, header: &[String]) -> Option<TtyLog> {
    let mut state = lines();
    let Lines::Held(held) = std::mem::replace(&mut *state, Lines::Off) else {
        return None;
    };
    let mask = Mask::of_process(store);
    let started = start(log_dir, mask, header, &held, SystemTime::now());
    let (open, tty, old_runs) = match started {
        Ok(started) => started,
        Err(error) => {
            drop(state);
            show_warning(&format!(
                "boot log: {}: {error}; the boot goes on without a log",
                log_dir.display()
            ));
            return None;
        }
    };
    *state = open;
    drop(state);
    if let Err(error) = old_runs {
        warn(&format!(
            "boot log: an old run stays in {}: {error}",
            log_dir.display()
        ));
    }
    Some(tty)
}

type Started = (Lines, TtyLog, std::io::Result<()>);

/// The two files of a run that starts at `now`, and whether the host removed
/// the old runs.
fn start(
    log_dir: &Path,
    mask: Mask,
    header: &[String],
    held: &[String],
    now: SystemTime,
) -> std::io::Result<Started> {
    let folder = RunFolder::create(log_dir, now, std::process::id())?;
    let (open, tty) = fill(folder, mask, header, held, now)?;
    Ok((open, tty, remove_old_runs(log_dir, RUNS_KEPT, now)))
}

/// Starts both files in `folder`, or removes it if the host refuses one.
fn fill(
    folder: RunFolder,
    mask: Mask,
    header: &[String],
    held: &[String],
    now: SystemTime,
) -> std::io::Result<(Lines, TtyLog)> {
    match create_files(&folder.path, &mask, header, held, now) {
        Ok((report, tty)) => {
            let open = Lines::Open {
                report,
                mask,
                _folder: folder,
            };
            Ok((open, tty))
        }
        Err(error) => {
            folder.discard();
            Err(error)
        }
    }
}

fn create_files(
    run: &Path,
    mask: &Mask,
    header: &[String],
    held: &[String],
    now: SystemTime,
) -> std::io::Result<(Report, TtyLog)> {
    let file = CappedFile::create(&run.join(TTY_FILE), FILE_BYTES)?;
    let mut report = Report::create(&run.join(REPORT_FILE), FILE_BYTES)?;
    let args = std::env::args_os().map(|arg| arg.to_string_lossy().into_owned());
    let first = [
        format!(
            "CellGov {} commit {}",
            env!("CARGO_PKG_VERSION"),
            option_env!("BUILD_COMMIT").unwrap_or("unknown")
        ),
        format!("started {}", utc_text(now)),
        format!("command: {}", mask.command(args)),
    ];
    for line in &first {
        report.line(line)?;
    }
    for line in header.iter().chain(held) {
        report.line(&mask.line(line))?;
    }
    Ok((report, TtyLog { file }))
}

/// Ends the log of the boot, if there is one.
pub(crate) fn close() {
    let ended = std::mem::replace(&mut *lines(), Lines::Off);
    if let Lines::Open { mut report, .. } = ended {
        if let Err(error) = report.end() {
            show_warning(&format!("boot log: {REPORT_FILE}: {error}"));
        }
    }
}

/// Takes the guest's bytes, unchanged, in the order of the writes.
#[derive(Debug)]
pub(crate) struct TtyLog {
    file: CappedFile,
}

impl GuestReceiver for TtyLog {
    fn write(&mut self, _stream: GuestStream, bytes: &[u8]) {
        match self.file.write(bytes) {
            Wrote::All | Wrote::Nothing => {}
            Wrote::Cut => warn(&format!(
                "boot log: {TTY_FILE} is cut: it holds the first {FILE_BYTES} bytes of the \
                 guest's text"
            )),
            Wrote::Refused(error) => warn(&format!(
                "boot log: {TTY_FILE}: {error}; the boot goes on without it"
            )),
        }
    }

    /// A refused log fails no boot.
    fn finish(&mut self) -> Result<(), GuestOutputError> {
        Ok(())
    }
}

#[cfg(test)]
#[path = "tests/lines_tests.rs"]
mod tests;
