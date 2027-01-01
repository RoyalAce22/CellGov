//! Copies each message that the command prints to the log of its boot.

use std::path::Path;
use std::sync::{Mutex, MutexGuard, PoisonError, TryLockError};
use std::time::{Duration, Instant, SystemTime};

use crate::capped::{both, LogFile, Report, LIMITS};
use crate::compress::compress_old_runs;
use crate::ending::{End, Stop};
use crate::folder::{
    point_to_newest, remove_old_runs, RunFolder, LATEST_FILE, RUNS_KEPT, TTY_FILE,
};
use crate::head::{self, Build, Subject};
use crate::mask::{CommandLine, Mask};
use crate::Level;

/// Copies `lines` as one message, without the empty lines that set the block
/// apart on a terminal.
pub fn copy_block(level: Level, lines: &[String]) {
    let text = lines.join("\n");
    let text = text.trim_matches('\n');
    if !text.is_empty() {
        copy(level, text);
    }
}

/// Ends the warning that the host refused a byte or a file of a log.
const GOES_ON: &str = "the boot goes on without it";

/// The warning about `error`, which names the log that the host refused.
pub(crate) fn refusal(error: &std::io::Error) -> String {
    format!("boot log: {error}; {GOES_ON}")
}

/// The start of the warning that the host refused a part of the guest's text.
fn tty_refusal_start() -> String {
    format!("boot log: {TTY_FILE}: ")
}

/// Whether `line` of a log has the warning that the host refused a part of
/// the guest's text.
pub(crate) fn is_tty_refusal(line: &str) -> bool {
    line.contains(&tty_refusal_start()) && line.ends_with(GOES_ON)
}

/// Shows a warning about a log to the user. It must not panic: a refused log
/// does not stop the boot.
type ShowWarning = fn(&str);

/// Shows a warning about the log and copies it.
fn warn(show: ShowWarning, line: &str) {
    show(line);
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
        show: ShowWarning,
        messages: Vec<Held>,
    },
    Open(Box<OpenReport>),
}

#[derive(Debug)]
struct OpenReport {
    start: Start,
    show: ShowWarning,
    report: Report,
    mask: Mask,
    stop: Option<Stop>,
    /// Drops after `report`, so that the run counts as ended only after the
    /// report files close.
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
        for (level, text) in texts {
            first = both(first, self.message(level, &text));
        }
        first
    }
}

static LINES: Mutex<Lines> = Mutex::new(Lines::Off);

fn lines() -> MutexGuard<'static, Lines> {
    LINES.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Shows a warning where the test harness captures it.
#[cfg(test)]
#[expect(
    clippy::print_stderr,
    reason = "the harness captures only the print macros"
)]
pub(crate) fn show(line: &str) {
    eprintln!("{line}");
}

/// Runs `work` as a part of a write to the log.
#[cfg(test)]
pub(crate) fn inside_a_write(work: impl FnOnce()) {
    let _state = lines();
    work();
}

/// Gives each log of the open run these `limits`.
#[cfg(test)]
pub(crate) fn limit(tty: &mut TtyLog, limits: crate::capped::Limits) {
    tty.file.limits = limits;
    if let Lines::Open(open) = &mut *lines() {
        open.report.file.limits = limits;
        open.report.brief.limits = limits;
    }
}

/// Starts the time of the run, and keeps the messages from here on for a log
/// that [`open`] starts. `show` shows each warning about the log, and it must
/// not panic.
pub fn hold(show: fn(&str)) {
    *lines() = Lines::Held {
        start: Start::now(),
        show,
        messages: Vec::new(),
    };
}

/// Copies `text` to the log as one record, or does nothing in a command with
/// no log or for an empty `text`. The record hides host paths, the name of the
/// user and console identifiers.
pub fn copy(level: Level, text: &str) {
    // An empty line sets parts of the output apart on a terminal.
    if !text.trim().is_empty() {
        copy_to(lines(), level, text);
    }
}

/// Copies the panic `text` as [`copy`] does, but never waits for the lock of
/// the log. The panicking thread itself can hold it. The next message or the
/// end of the log then takes the text first.
pub(crate) fn copy_or_leave(level: Level, text: String) {
    match LINES.try_lock() {
        Ok(state) => copy_to(state, level, &text),
        Err(TryLockError::Poisoned(state)) => copy_to(state.into_inner(), level, &text),
        Err(TryLockError::WouldBlock) => left().push((level, text)),
    }
}

/// The panic texts that [`copy_or_leave`] left, with their levels.
static LEFT: Mutex<Vec<(Level, String)>> = Mutex::new(Vec::new());

fn left() -> MutexGuard<'static, Vec<(Level, String)>> {
    LEFT.lock().unwrap_or_else(PoisonError::into_inner)
}

fn copy_to(mut state: MutexGuard<'static, Lines>, level: Level, text: &str) {
    let (written, show) = match &mut *state {
        Lines::Off => return,
        Lines::Held {
            start, messages, ..
        } => {
            messages.push(Held {
                at: start.clock.elapsed(),
                level,
                text: text.to_string(),
            });
            return;
        }
        Lines::Open(open) => {
            let left = open.take_left();
            (both(left, open.message(level, text)), open.show)
        }
    };
    drop(state);
    if let Err(error) = written {
        // `Report::message` puts the refusal of one log in the other one.
        show(&refusal(&error));
    }
}

/// The program that writes the log.
#[derive(Debug, Clone, Default)]
pub struct Program {
    /// Its build, for the head of the log.
    pub build: Build,
    /// The command line that started it.
    pub command: CommandLine,
}

/// Starts the log of a boot of `subject` in `log_dir`, if [`hold`] ran. The
/// report starts with its head, and the held messages follow as records. The
/// held messages and the values from the command go through the mask of
/// [`copy`]. `store` encloses the PS3 VFS root. The result takes the guest's
/// text.
///
/// `started` runs when the log is open. The caller gives [`panicked`] and
/// [`interrupted`] the abnormal ends of the process there.
///
/// [`panicked`]: crate::panicked
/// [`interrupted`]: crate::interrupted
///
/// A refusal of the host gives a warning, and the boot gets no log.
pub fn open(
    log_dir: &Path,
    store: &Path,
    subject: &Subject,
    program: &Program,
    started: impl FnOnce(),
) -> Option<TtyLog> {
    let mut state = lines();
    let held = std::mem::replace(&mut *state, Lines::Off);
    let Lines::Held {
        start,
        show,
        messages,
    } = held
    else {
        return None;
    };
    let mask = Mask::of_process(store, &subject.paths, &program.command);
    let run = start_run(log_dir, mask, subject, program, &messages, start, show);
    let (open, tty, warnings) = match run {
        Ok(run) => run,
        Err(error) => {
            drop(state);
            show(&format!(
                "boot log: {}: {error}; the boot goes on without a log",
                log_dir.display()
            ));
            return None;
        }
    };
    *state = open;
    drop(state);
    started();
    for warning in warnings {
        warn(show, &warning);
    }
    compress_aside(log_dir, show);
    Some(tty)
}

/// Compresses the old runs of `log_dir` on a thread of its own, because large
/// logs take seconds. The end of the process stops the thread, and the next
/// boot then finishes the work.
fn compress_aside(log_dir: &Path, show: ShowWarning) {
    let dir = log_dir.to_path_buf();
    let refused = move |dir: &Path, error: std::io::Error| {
        let dir = dir.display();
        let line = format!("boot log: an old run stays uncompressed in {dir}: {error}");
        warn(show, &line);
    };
    let work = move || {
        if let Err(error) = compress_old_runs(&dir) {
            refused(&dir, error);
        }
    };
    let thread = std::thread::Builder::new().name("boot-log".to_string());
    if let Err(error) = thread.spawn(work) {
        refused(log_dir, error);
    }
}

type Started = (Lines, TtyLog, Vec<String>);

/// The files of a run that started at `start`, and the warnings about the
/// other runs of the log folder.
fn start_run(
    log_dir: &Path,
    mask: Mask,
    subject: &Subject,
    program: &Program,
    held: &[Held],
    start: Start,
    show: ShowWarning,
) -> std::io::Result<Started> {
    let label = subject.label(&mask);
    let folder = RunFolder::create(log_dir, start.date, &label, std::process::id())?;
    let run = folder.path.clone();
    let (open, tty) = fill(folder, mask, subject, program, held, start, show)?;
    let mut warnings = Vec::new();
    if let Err(error) = remove_old_runs(log_dir, RUNS_KEPT, start.date) {
        let dir = log_dir.display();
        warnings.push(format!("boot log: an old run stays in {dir}: {error}"));
    }
    if let Err(error) = point_to_newest(log_dir, &run) {
        let file = log_dir.join(LATEST_FILE);
        warnings.push(format!("boot log: {}: {error}", file.display()));
    }
    Ok((open, tty, warnings))
}

/// Starts each file in `folder`, or removes it if the host refuses one.
fn fill(
    folder: RunFolder,
    mask: Mask,
    subject: &Subject,
    program: &Program,
    held: &[Held],
    start: Start,
    show: ShowWarning,
) -> std::io::Result<(Lines, TtyLog)> {
    match create_files(&folder.path, &mask, subject, program, held, start.date) {
        Ok((report, file)) => {
            let tty = TtyLog { file, show };
            let open = OpenReport {
                start,
                show,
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
    subject: &Subject,
    program: &Program,
    held: &[Held],
    date: SystemTime,
) -> std::io::Result<(Report, LogFile)> {
    let tty = LogFile::create(run, TTY_FILE, LIMITS)?;
    let mut report = Report::create(run, LIMITS)?;
    for line in head::lines(mask, date, program, subject) {
        report.head(&line)?;
    }
    for Held { at, level, text } in held {
        report.message(*at, *level, &mask.line(text))?;
    }
    Ok((report, tty))
}

/// Keeps `stop` for the last record.
pub fn stopped(stop: Stop) {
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
pub(crate) fn finish(end: End) {
    let state = match end {
        End::Interrupt => lines_in_time(),
        End::Exit { .. } | End::Panic => Some(lines()),
    };
    let Some(mut state) = state else {
        return;
    };
    let mut refused = None;
    // The lock stays until the files close. A `close` on another thread waits
    // for it, so the process does not exit there during the write.
    if let Lines::Open(mut open) = std::mem::replace(&mut *state, Lines::Off) {
        let left = open.take_left();
        let text = end.text(open.stop, open.start.clock.elapsed());
        let last = open.message(Level::Info, &text);
        refused = both(left, last).err().map(|error| (open.show, error));
    }
    if end == End::Interrupt {
        // The other threads still run until Ctrl-C ends the process. Each one
        // stops at its next use of the log, so none adds to a file after the
        // last record or ends the process with an exit code of its own.
        std::mem::forget(state);
    } else {
        drop(state);
    }
    if let Some((show, error)) = refused {
        show(&format!("boot log: {error}"));
    }
}

/// Takes the guest's bytes, unchanged, in the order of the writes.
#[derive(Debug)]
pub struct TtyLog {
    file: LogFile,
    show: ShowWarning,
}

impl TtyLog {
    /// Takes the next `bytes` of the guest. A refused log fails no boot.
    pub fn write(&mut self, bytes: &[u8]) {
        // The thread of the progress bar copies messages too. The lock keeps
        // them from landing between the text and its note in the report.
        let mut state = lines();
        let (offset, was_cut, old_gap) = (self.file.taken(), self.file.is_cut(), self.file.gap());
        let wrote = self.file.write(bytes);
        if let Lines::Open(open) = &mut *state {
            let at = open.start.clock.elapsed();
            let taken = self.file.taken() - offset;
            open.report.guest_printed(at, offset, taken);
        }
        // `warn` takes the lock again.
        drop(state);
        if self.file.is_cut() && !was_cut {
            let line = format!(
                "boot log: {TTY_FILE} is cut: it holds the first {} bytes of the guest's text, \
                 and the end files hold the last ones",
                self.file.limits.start
            );
            warn(self.show, &line);
        }
        if let Some(gap) = self.file.gap().filter(|gap| Some(*gap) != old_gap) {
            // The terminal shows only the first cut.
            copy(Level::Warn, &gap.text(TTY_FILE));
        }
        if let Err(error) = wrote {
            let line = format!("{}{error}; {GOES_ON}", tty_refusal_start());
            warn(self.show, &line);
        }
    }
}

#[cfg(test)]
#[path = "tests/lines_tests.rs"]
mod tests;
