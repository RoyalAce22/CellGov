//! Copies each message that the command prints, and the text of the guest, to
//! the log of its boot.

use std::cell::Cell;
use std::path::Path;
use std::sync::{Mutex, MutexGuard, PoisonError, TryLockError};
use std::time::{Duration, Instant, SystemTime};

use crate::compress::compress_old_runs;
use crate::ending::{End, Stop};
use crate::files::RunFiles;
use crate::folder::{point_to_newest, remove_old_runs, RunFolder, LATEST_FILE, RUNS_KEPT};
use crate::folders::Folders;
use crate::guest_text::TextSource;
use crate::head::{Build, Head, Subject};
use crate::recent;
use crate::record::passes;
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
    /// The duration of the run counts from here.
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

thread_local! {
    /// Whether this thread runs the boot. Only such a thread has a fixed place
    /// for its messages among the steps.
    static RUNS_THE_BOOT: Cell<bool> = const { Cell::new(false) };
}

/// A message with its place in the run and the history at its time.
#[derive(Debug)]
struct Message {
    /// `None` for a message of a thread that does not run the boot.
    step: Option<u64>,
    level: Level,
    text: String,
    calls: Option<String>,
    /// Whether it says how the run ended. No filter drops such a message.
    is_end: bool,
}

impl Message {
    /// The message `text`, with the history that its level gives it.
    fn new(level: Level, text: &str) -> Self {
        let runs_the_boot = RUNS_THE_BOOT.get();
        let calls = match level {
            _ if runs_the_boot => recent::for_record(level),
            // This read does not change the history that a later record of the
            // boot gets.
            Level::Fatal | Level::Error => recent::recent_calls().text(),
            _ => None,
        };
        Self {
            step: runs_the_boot.then(recent::step),
            level,
            text: text.to_owned(),
            calls,
            is_end: false,
        }
    }

    /// The message `text`, which ends the run, with the whole history.
    fn of_end(level: Level, text: &str) -> Self {
        Self {
            calls: recent::for_record(Level::Fatal),
            ..Self::last(level, text)
        }
    }

    /// The message `text`, which ends the run, with no history.
    fn last(level: Level, text: &str) -> Self {
        Self {
            step: Some(recent::step()),
            level,
            text: text.to_owned(),
            calls: None,
            is_end: true,
        }
    }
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
        messages: Vec<Message>,
    },
    Open(Box<OpenLog>),
}

#[derive(Debug)]
struct OpenLog {
    start: Instant,
    show: ShowWarning,
    files: RunFiles,
    folders: Folders,
    lowest: Level,
    stop: Option<Stop>,
    /// The messages with no place among the steps. They come after the last
    /// record.
    asides: Vec<Message>,
    /// Drops after `files`, so that the run counts as ended only after the files
    /// close.
    folder: RunFolder,
}

impl OpenLog {
    fn message(&mut self, message: Message) {
        let passes = message.is_end || passes(message.level, self.lowest);
        let Some(step) = message.step else {
            if passes {
                self.asides.push(message);
            }
            return;
        };
        let text = self.folders.relative(&message.text);
        let calls = message.calls.as_deref();
        self.files
            .message(step, message.level, &text, calls, passes);
    }

    /// Writes the messages that [`copy_or_leave`] left.
    fn take_left(&mut self) {
        // In the head of the loop, the guard of `left` would live through the
        // writes, and the copy of a panic in one of them would wait for it
        // forever.
        let messages = std::mem::take(&mut *left());
        for message in messages {
            self.message(message);
        }
    }

    /// Writes the last records of a run that ended with `end`.
    fn finish(&mut self, end: End) {
        let step = recent::step();
        self.files.end_lines(step);
        self.take_left();
        if end == End::Interrupt {
            self.message(Message::of_end(Level::Info, INTERRUPTED));
        }
        self.message(Message::last(Level::Info, &end.text(self.stop)));
        for aside in std::mem::take(&mut self.asides) {
            let text = self.folders.relative(&aside.text);
            let calls = aside.calls.as_deref();
            self.files.aside(step, aside.level, &text, calls);
        }
        self.files.set_duration(self.start.elapsed());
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
pub(crate) fn limit(limits: crate::capped::Limits) {
    if let Lines::Open(open) = &mut *lines() {
        open.files.limit(limits);
    }
}

/// Starts the time of the run, and keeps the messages from here on for a log
/// that [`open`] starts. This thread runs the boot. `show` shows each warning
/// about the log, and it must not panic.
pub fn hold(show: fn(&str)) {
    RUNS_THE_BOOT.set(true);
    *lines() = Lines::Held {
        start: Start::now(),
        show,
        messages: Vec::new(),
    };
}

/// Copies `text` to the log as one record, or does nothing in a command with
/// no log or for an empty `text`. The record has the step count of the run.
///
/// The terminal is not filtered, but the log can leave out a `level`. A record
/// at [`Level::Error`] or [`Level::Fatal`] also gets the history of
/// [`recent_calls`](crate::recent_calls).
///
/// A message of a thread that does not run the boot has no step count. It comes
/// after the last record of the log.
pub fn copy(level: Level, text: &str) {
    // An empty line sets parts of the output apart on a terminal.
    if !text.trim().is_empty() {
        copy_to(lines(), || Message::new(level, text));
    }
}

/// Copies `text` as [`copy`] does, for the end of a run. The log keeps the
/// record at any `level`, with the history of the run.
pub fn copy_end(level: Level, text: &str) {
    copy_to(lines(), || Message::of_end(level, text));
}

/// Copies the panic `text` as [`copy`] does, but never waits for the lock of
/// the log. The panicking thread itself can hold it. The next message or the
/// end of the log then takes the text first.
pub(crate) fn copy_or_leave(level: Level, text: &str) {
    let message = || Message::new(level, text);
    match LINES.try_lock() {
        Ok(state) => copy_to(state, message),
        Err(TryLockError::Poisoned(state)) => copy_to(state.into_inner(), message),
        Err(TryLockError::WouldBlock) => {
            let message = message();
            left().push(message);
        }
    }
}

/// The messages that [`copy_or_leave`] left.
static LEFT: Mutex<Vec<Message>> = Mutex::new(Vec::new());

fn left() -> MutexGuard<'static, Vec<Message>> {
    LEFT.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Copies the result of `message`, which a command with no log does not call.
fn copy_to(mut state: MutexGuard<'static, Lines>, message: impl FnOnce() -> Message) {
    match &mut *state {
        Lines::Off => {}
        Lines::Held { messages, .. } => messages.push(message()),
        Lines::Open(_) => {
            let message = message();
            write_to(state, |open| {
                open.take_left();
                open.message(message);
            });
        }
    }
}

/// Runs `work` on the open log, and then shows its warnings. The lock is free by
/// then.
fn write_to(mut state: MutexGuard<'static, Lines>, work: impl FnOnce(&mut OpenLog)) {
    let Lines::Open(open) = &mut *state else {
        return;
    };
    work(open);
    let (warnings, show) = (open.files.take_unshown(), open.show);
    drop(state);
    for warning in warnings {
        show(&warning);
    }
}

/// The program that writes the log.
#[derive(Debug, Clone, Default)]
pub struct Program {
    /// Its build, for the head of the log.
    pub build: Build,
    /// Each argument that started it, the program first.
    pub args: Vec<String>,
}

/// Starts the log of a boot of `subject` in `log_dir`, if [`hold`] ran. The
/// held messages come first. The log has the messages from
/// [`Level::Fatal`] down to `lowest`. The result takes the guest's text.
///
/// `started` runs when the log is open. There the caller installs the hooks
/// that call [`panicked`] and [`interrupted`].
///
/// [`panicked`]: crate::panicked
/// [`interrupted`]: crate::interrupted
///
/// If the host refuses the folder or a file of the log, `open` shows a warning,
/// and the boot gets no log.
pub fn open(
    log_dir: &Path,
    subject: &Subject,
    program: &Program,
    lowest: Level,
    started: impl FnOnce(),
) -> Option<GuestLog> {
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
    let mut open = match start_run(log_dir, subject, program, start, show, lowest) {
        Ok(open) => open,
        Err(error) => {
            drop(state);
            show(&format!("boot log: {}: {error}", log_dir.display()));
            return None;
        }
    };
    let run = open.folder.path.clone();
    for message in messages {
        open.message(message);
    }
    *state = Lines::Open(Box::new(open));
    drop(state);
    started();
    if let Err(error) = remove_old_runs(log_dir, RUNS_KEPT, start.date) {
        let dir = log_dir.display();
        warn(
            show,
            &format!("boot log: remove an old run in {dir}: {error}"),
        );
    }
    if let Err(error) = point_to_newest(log_dir, &run) {
        let file = log_dir.join(LATEST_FILE);
        warn(show, &format!("boot log: {}: {error}", file.display()));
    }
    compress_aside(log_dir, show);
    Some(GuestLog(()))
}

/// Compresses the old runs of `log_dir` on a thread of its own, because large
/// logs take seconds. The end of the process stops the thread, and the next
/// boot then finishes the work.
fn compress_aside(log_dir: &Path, show: ShowWarning) {
    let dir = log_dir.to_path_buf();
    let refused = move |dir: &Path, error: std::io::Error| {
        let dir = dir.display();
        let line = format!("boot log: compress an old run in {dir}: {error}");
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

/// The log of a run that started at `start`, in a new folder of `log_dir`.
///
/// # Errors
///
/// Returns the host's error if it refuses the folder or a file. No folder stays
/// then.
fn start_run(
    log_dir: &Path,
    subject: &Subject,
    program: &Program,
    start: Start,
    show: ShowWarning,
    lowest: Level,
) -> std::io::Result<OpenLog> {
    let folder = RunFolder::create(log_dir, start.date, &subject.label(), std::process::id())?;
    let folders = Folders::of_run(&folder.path);
    let head = Head::new(&folders, start.date, program, subject);
    let (folder, files) = create_files(folder, &head, lowest)?;
    Ok(OpenLog {
        start: start.clock,
        show,
        files,
        folders,
        lowest,
        stop: None,
        asides: Vec::new(),
        folder,
    })
}

/// Starts each file in `folder`, or removes the folder if the host refuses one.
fn create_files(
    folder: RunFolder,
    head: &Head,
    lowest: Level,
) -> std::io::Result<(RunFolder, RunFiles)> {
    match RunFiles::create(&folder.path, head, lowest) {
        Ok(files) => Ok((folder, files)),
        Err(error) => {
            folder.discard();
            Err(error)
        }
    }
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

/// The message with the history of a run that Ctrl-C ends.
const INTERRUPTED: &str = "run: stopped by Ctrl-C";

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
    let mut unshown = None;
    // The lock stays until the files close. A `close` on another thread waits
    // for it, so the process does not exit there during the write.
    if let Lines::Open(mut open) = std::mem::replace(&mut *state, Lines::Off) {
        open.finish(end);
        unshown = Some((open.files.take_unshown(), open.show));
    }
    if end == End::Interrupt {
        // The other threads still run until Ctrl-C ends the process. Each one
        // stops at its next use of the log, so none adds to a file after the
        // last record or ends the process with an exit code of its own.
        std::mem::forget(state);
    } else {
        drop(state);
    }
    if let Some((warnings, show)) = unshown {
        for warning in warnings {
            show(&warning);
        }
    }
}

/// Takes the guest's text for the open log.
#[derive(Debug)]
pub struct GuestLog(());

impl GuestLog {
    /// Takes the next `bytes` of `source`, in the order of the writes. A refused
    /// log fails no boot.
    pub fn write(&mut self, source: TextSource, bytes: &[u8]) {
        write_to(lines(), |open| {
            open.files.guest_text(recent::step(), source, bytes);
        });
    }

    /// Writes the part of each line that the guest did not end.
    pub fn finish(&mut self) {
        write_to(lines(), |open| open.files.end_lines(recent::step()));
    }
}

#[cfg(test)]
#[path = "tests/lines_tests.rs"]
mod tests;
