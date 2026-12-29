//! Copies each message that the command prints to the log of its boot.

use std::path::Path;
use std::sync::{Mutex, MutexGuard, PoisonError, TryLockError};
use std::time::{Duration, Instant, SystemTime};

use cellgov_boot::GuestStream;

use super::capped::{CappedFile, Report, Wrote, FILE_BYTES};
use super::ending::{watch, End, Stop};
use super::folder::{remove_old_runs, utc_text, RunFolder, REPORT_FILE, RUNS_KEPT, TTY_FILE};
use super::mask::Mask;
use super::record::Level;
use crate::guest_output::{GuestOutputError, GuestReceiver};

/// `std::println!`, with a copy of the message in the log of the boot, at
/// [`Level::Info`].
macro_rules! println {
    () => {
        $crate::boot_log::out_line($crate::boot_log::Level::Info, "")
    };
    ($($arg:tt)*) => {
        $crate::boot_log::out_line(
            $crate::boot_log::Level::Info,
            &::std::format!($($arg)*),
        )
    };
}

/// `std::eprintln!`, with a copy of the message in the log of the boot, at
/// [`Level::Info`].
macro_rules! eprintln {
    () => {
        $crate::boot_log::err_line($crate::boot_log::Level::Info, "")
    };
    ($($arg:tt)*) => {
        $crate::boot_log::err_line(
            $crate::boot_log::Level::Info,
            &::std::format!($($arg)*),
        )
    };
}

/// Prints `line` on stdout and copies it.
pub(crate) fn out_line(level: Level, line: &str) {
    std::println!("{line}");
    copy(level, line);
}

/// Prints `line` on stderr and copies it.
pub(crate) fn err_line(level: Level, line: &str) {
    std::eprintln!("{line}");
    copy(level, line);
}

/// Prints the warning `line` on stderr and copies it.
pub(crate) fn warn_line(line: &str) {
    err_line(Level::Warn, line);
}

/// Prints `lines` on stdout and copies them as one message.
pub(crate) fn out_block(level: Level, lines: &[String]) {
    for line in lines {
        std::println!("{line}");
    }
    copy_block(level, lines);
}

/// Prints `lines` on stderr and copies them as one message.
pub(crate) fn err_block(level: Level, lines: &[String]) {
    for line in lines {
        std::eprintln!("{line}");
    }
    copy_block(level, lines);
}

/// Copies `lines` without the empty lines that set the block apart on a
/// terminal.
fn copy_block(level: Level, lines: &[String]) {
    let text = lines.join("\n");
    let text = text.trim_matches('\n');
    if !text.is_empty() {
        copy(level, text);
    }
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
    copy(Level::Warn, line);
}

/// When the run started.
#[derive(Debug, Clone, Copy)]
struct Start {
    /// The time of a record counts from here.
    clock: Instant,
    /// The head of the log and the name of the run folder have this time.
    date: SystemTime,
}

impl Start {
    fn now() -> Self {
        Self {
            clock: Instant::now(),
            date: SystemTime::now(),
        }
    }
}

/// A message that waits for its log.
#[derive(Debug)]
struct Held {
    at: Duration,
    level: Level,
    text: String,
}

/// The log of the one boot that a process runs.
#[derive(Debug)]
enum Lines {
    /// The command writes no log.
    Off,
    /// The boot is not certain yet. Its messages wait for [`open`].
    Held {
        start: Start,
        messages: Vec<Held>,
    },
    Open(Box<OpenReport>),
}

#[derive(Debug)]
struct OpenReport {
    start: Start,
    report: Report,
    mask: Mask,
    stop: Option<Stop>,
    /// Drops after `report`, so that the run counts as ended only after the
    /// report file closes.
    _folder: RunFolder,
}

impl OpenReport {
    /// Writes the record of the message `text`.
    fn message(&mut self, level: Level, text: &str) -> std::io::Result<()> {
        let at = self.start.clock.elapsed();
        self.report.message(at, level, &self.mask.line(text))
    }

    /// Writes the records of the texts that [`copy_or_leave`] left.
    fn take_left(&mut self) -> std::io::Result<()> {
        // In the head of the loop, the guard of `left` would live through the
        // writes, and the copy of a panic in one of them would wait for it
        // forever.
        let texts = std::mem::take(&mut *left());
        let mut first = Ok(());
        for text in texts {
            first = first.and(self.message(Level::Error, &text));
        }
        first
    }
}

static LINES: Mutex<Lines> = Mutex::new(Lines::Off);

fn lines() -> MutexGuard<'static, Lines> {
    LINES.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Runs `work` as a part of a write to the log.
#[cfg(test)]
pub(super) fn inside_a_write(work: impl FnOnce()) {
    let _state = lines();
    work();
}

/// Starts the time of the run, and keeps the messages from here on for a log
/// that [`open`] starts.
pub(crate) fn hold() {
    *lines() = Lines::Held {
        start: Start::now(),
        messages: Vec::new(),
    };
    cellgov_terminal::progress::copy_plain_lines(|line| copy(Level::Info, line));
}

/// Copies `text` to the log as one record, with its host paths and console
/// identifiers masked, or does nothing in a command with no log.
pub(crate) fn copy(level: Level, text: &str) {
    copy_to(lines(), level, text);
}

/// Copies the panic `text` as [`copy`] does, but never waits for the lock of
/// the log. The panicking thread itself can hold it. The next message or the
/// end of the log then takes the text first.
pub(super) fn copy_or_leave(text: String) {
    match LINES.try_lock() {
        Ok(state) => copy_to(state, Level::Error, &text),
        Err(TryLockError::Poisoned(state)) => copy_to(state.into_inner(), Level::Error, &text),
        Err(TryLockError::WouldBlock) => left().push(text),
    }
}

/// The panic texts that [`copy_or_leave`] left.
static LEFT: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn left() -> MutexGuard<'static, Vec<String>> {
    LEFT.lock().unwrap_or_else(PoisonError::into_inner)
}

fn copy_to(mut state: MutexGuard<'static, Lines>, level: Level, text: &str) {
    let refused = match &mut *state {
        Lines::Off => Ok(()),
        Lines::Held { start, messages } => {
            messages.push(Held {
                at: start.clock.elapsed(),
                level,
                text: text.to_string(),
            });
            Ok(())
        }
        Lines::Open(open) => {
            let left = open.take_left();
            left.and(open.message(level, text))
        }
    };
    drop(state);
    if let Err(error) = refused {
        // The report took its last line, so the warning goes only to stderr.
        show_warning(&format!(
            "boot log: {REPORT_FILE}: {error}; the boot goes on without it"
        ));
    }
}

/// Starts the log of a boot in `log_dir`, if [`hold`] ran. The report starts
/// with a head: the version, the start time, the command line and `header`.
/// The held messages follow as records. Each line goes through the mask of
/// [`copy`]. `store` encloses the PS3 VFS root. The result takes the guest's
/// text.
///
/// A refusal of the host gives a warning, and the boot gets no log.
pub(crate) fn open(log_dir: &Path, store: &Path, header: &[String]) -> Option<TtyLog> {
    let mut state = lines();
    let Lines::Held { start, messages } = std::mem::replace(&mut *state, Lines::Off) else {
        return None;
    };
    let mask = Mask::of_process(store);
    let started = start_run(log_dir, mask, header, &messages, start);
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
    watch();
    if let Err(error) = old_runs {
        warn(&format!(
            "boot log: an old run stays in {}: {error}",
            log_dir.display()
        ));
    }
    Some(tty)
}

type Started = (Lines, TtyLog, std::io::Result<()>);

/// The two files of a run that started at `start`, and whether the host
/// removed the old runs.
fn start_run(
    log_dir: &Path,
    mask: Mask,
    header: &[String],
    held: &[Held],
    start: Start,
) -> std::io::Result<Started> {
    let folder = RunFolder::create(log_dir, start.date, std::process::id())?;
    let (open, tty) = fill(folder, mask, header, held, start)?;
    Ok((open, tty, remove_old_runs(log_dir, RUNS_KEPT, start.date)))
}

/// Starts both files in `folder`, or removes it if the host refuses one.
fn fill(
    folder: RunFolder,
    mask: Mask,
    header: &[String],
    held: &[Held],
    start: Start,
) -> std::io::Result<(Lines, TtyLog)> {
    match create_files(&folder.path, &mask, header, held, start.date) {
        Ok((report, tty)) => {
            let open = OpenReport {
                start,
                report,
                mask,
                stop: None,
                _folder: folder,
            };
            Ok((Lines::Open(Box::new(open)), tty))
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
    held: &[Held],
    date: SystemTime,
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
        format!("started {}", utc_text(date)),
        format!("command: {}", mask.command(args)),
    ];
    for line in &first {
        report.head(line)?;
    }
    for line in header {
        report.head(&mask.line(line))?;
    }
    for Held { at, level, text } in held {
        report.message(*at, *level, &mask.line(text))?;
    }
    Ok((report, TtyLog { file }))
}

/// Keeps `stop` for the last record.
pub(crate) fn stopped(stop: Stop) {
    if let Lines::Open(open) = &mut *lines() {
        open.stop = Some(stop);
    }
}

/// The longest wait of Ctrl-C for the lock of the log. A write that the host
/// does not finish can hold the lock, and Ctrl-C must still end the process.
const INTERRUPT_WAIT: Duration = Duration::from_millis(250);

/// The lock of the log, or `None` if another thread holds it for
/// [`INTERRUPT_WAIT`].
fn lines_in_time() -> Option<MutexGuard<'static, Lines>> {
    let start = Instant::now();
    loop {
        match LINES.try_lock() {
            Ok(state) => return Some(state),
            Err(TryLockError::Poisoned(state)) => return Some(state.into_inner()),
            Err(TryLockError::WouldBlock) if start.elapsed() < INTERRUPT_WAIT => {
                std::thread::sleep(Duration::from_millis(1));
            }
            Err(TryLockError::WouldBlock) => return None,
        }
    }
}

/// Writes the last record of the log, which says `end`, and closes the log, if
/// there is one.
pub(super) fn finish(end: End) {
    let state = match end {
        End::Interrupt => lines_in_time(),
        End::Exit { .. } | End::Panic => Some(lines()),
    };
    let Some(mut state) = state else {
        return;
    };
    let mut written = Ok(());
    // The lock stays until the files close. A `close` on another thread waits
    // for it, so the process does not exit there during the write.
    if let Lines::Open(mut open) = std::mem::replace(&mut *state, Lines::Off) {
        let left = open.take_left();
        let text = end.text(open.stop, open.start.clock.elapsed());
        let last = open.message(Level::Info, &text);
        written = left.and(last).and(open.report.end());
    }
    if end == End::Interrupt {
        // The other threads still run until Ctrl-C ends the process. Each one
        // stops at its next use of the log, so none adds to a file after the
        // last record or ends the process with an exit code of its own.
        std::mem::forget(state);
    } else {
        drop(state);
    }
    if let Err(error) = written {
        show_warning(&format!("boot log: {REPORT_FILE}: {error}"));
    }
}

/// Takes the guest's bytes, unchanged, in the order of the writes.
#[derive(Debug)]
pub(crate) struct TtyLog {
    file: CappedFile,
}

impl GuestReceiver for TtyLog {
    fn write(&mut self, _stream: GuestStream, bytes: &[u8]) {
        // The thread of the progress bar copies messages too. The lock keeps
        // them from landing between the text and its note in the report.
        let mut state = lines();
        let offset = self.file.taken;
        let wrote = self.file.write(bytes);
        if let Lines::Open(open) = &mut *state {
            let at = open.start.clock.elapsed();
            let taken = self.file.taken - offset;
            open.report.guest_printed(at, offset, taken);
        }
        // `warn` takes the lock again.
        drop(state);
        match wrote {
            Wrote::All | Wrote::Nothing => {}
            Wrote::Cut => warn(&format!(
                "boot log: {TTY_FILE} is cut: it holds the first {} bytes of the guest's text",
                self.file.cap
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
