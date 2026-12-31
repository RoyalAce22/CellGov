//! Makes the copy of a run that a user can send to another person.

use std::io;
use std::path::{Path, PathBuf};

use cellgov_ps3_abi::format::hdd0::HOME_DIR;

use super::clean::Cleaner;
use super::compress::read_log;
use super::folder::{files_of_log, newest_run, run_with_name, REPORT_FILE, TTY_FILE};
use super::head::{format_of, FORMAT};
use super::lines::GOES_ON;
use super::mask::Mask;

/// The file with the name of a user, in the directory of that user.
const USER_NAME_FILE: &str = "localusername";

/// The copy of one run.
#[derive(Debug)]
pub(crate) struct SharedCopy {
    /// The folder name of the run.
    pub(crate) run: String,
    /// What the copy does not have, one line for each kind.
    pub(crate) summary: Vec<String>,
    /// The whole text of the copy.
    pub(crate) text: String,
}

/// Why there is no copy.
#[derive(Debug, thiserror::Error)]
pub(crate) enum ShareError {
    #[error("no boot has a log in {}", log_dir.display())]
    NoRun { log_dir: PathBuf },
    #[error("no run has the name {run} in {}", log_dir.display())]
    UnknownRun { run: String, log_dir: PathBuf },
    #[error("the run {run} has no {REPORT_FILE}, so nothing says what its files hold")]
    NoReport { run: String },
    #[error(
        "the {REPORT_FILE} of the run {run} has {}, and this CellGov copies only format {FORMAT}. \
         A log of an older format does not mark the bytes of guest memory. Boot again, and copy \
         the new run",
        found.map_or_else(|| "no format number".to_string(), |found| format!("format {found}"))
    )]
    Format { run: String, found: Option<u32> },
    #[error("read {}: {source}", path.display())]
    Read {
        path: PathBuf,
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

/// Copies the run with the folder name `run` in `log_dir`, or the newest one.
/// The files of the run do not change.
///
/// `vfs_root` is the PS3 VFS root and `store` encloses it. The copy hides their
/// users and directories.
///
/// # Errors
///
/// Returns a [`ShareError`] in these cases:
///
/// - There is no such run, or it has no report.
/// - The report has another format.
/// - The host does not read a file, or a gzip file is damaged.
pub(crate) fn share(
    log_dir: &Path,
    run: Option<&str>,
    store: &Path,
    vfs_root: &Path,
) -> Result<SharedCopy, ShareError> {
    let run = find_run(log_dir, run)?;
    let name = run.file_name().unwrap_or_default().display().to_string();
    let report = read_pieces(&run, REPORT_FILE)?;
    let Some(first) = report.first().filter(|piece| piece.offset == 0) else {
        return Err(ShareError::NoReport { run: name });
    };
    let first_line = first.bytes.split(|b| *b == b'\n').next();
    let found = first_line.and_then(format_of);
    if found != Some(FORMAT) {
        return Err(ShareError::Format { run: name, found });
    }
    let guest = read_pieces(&run, TTY_FILE)?;
    let mut mask = Mask::of_process(store, &[]);
    mask.also_hide(&console_users(vfs_root)?);
    Ok(compose(name, &report, &guest, Cleaner::new(mask)))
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

/// The names of the users in the home directories below `vfs_root`. The guest
/// can print them.
fn console_users(vfs_root: &Path) -> Result<Vec<String>, ShareError> {
    let home = vfs_root.join(HOME_DIR);
    let users = match std::fs::read_dir(&home) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        users => at(&home, users)?,
    };
    let mut names = Vec::new();
    for user in users {
        let file = at(&home, user)?.path().join(USER_NAME_FILE);
        match std::fs::read(&file) {
            // A home directory can have a file beside the users, or a user with
            // no name.
            Err(error)
                if [io::ErrorKind::NotFound, io::ErrorKind::NotADirectory]
                    .contains(&error.kind()) => {}
            name => {
                let name = at(&file, name)?;
                let name = String::from_utf8_lossy(&name);
                names.push(name.trim_matches(char::is_control).to_string());
            }
        }
    }
    Ok(names)
}

/// Bytes of a log with no gap in them.
#[derive(Debug)]
struct Piece {
    /// The offset of the first byte in the log.
    offset: u64,
    bytes: Vec<u8>,
}

impl Piece {
    fn end(&self) -> u64 {
        // The offset comes from a file name, so it can be any number.
        self.offset.saturating_add(self.bytes.len() as u64)
    }

    /// The lines with the offset of each one. The last one can lack its end.
    fn lines(&self) -> impl Iterator<Item = (u64, &[u8])> {
        let mut offset = self.offset;
        self.bytes
            .split_inclusive(|b| *b == b'\n')
            .map(move |line| {
                let start = offset;
                offset = offset.saturating_add(line.len() as u64);
                (start, line)
            })
    }
}

/// The log `log` of the folder `run`. Two files with no gap between them give
/// one piece, because a line can go on from one to the other.
fn read_pieces(run: &Path, log: &str) -> Result<Vec<Piece>, ShareError> {
    let mut pieces: Vec<Piece> = Vec::new();
    for (offset, path) in at(run, files_of_log(run, log))? {
        let bytes = at(&path, read_log(&path))?;
        match pieces.last_mut().filter(|last| last.end() == offset) {
            Some(last) => last.bytes.extend(bytes),
            None => pieces.push(Piece { offset, bytes }),
        }
    }
    Ok(pieces)
}

/// `line` without its line end.
fn content(line: &[u8]) -> &[u8] {
    line.strip_suffix(b"\n").unwrap_or(line)
}

/// Whether `line` of the report is the last record of a run. Another record can
/// quote the guest's text, which can look like it.
fn is_last_record(line: &str) -> bool {
    after_time(line).is_some_and(|rest| rest.starts_with("INFO  run: ended, "))
}

/// The level and the text of the record that starts with `line`, or `None` for
/// a further line of a record.
fn after_time(line: &str) -> Option<&str> {
    // The time is before the first space. A further line has a `|` there.
    let (time, rest) = line.trim_start().split_once(' ')?;
    (time != "|").then_some(rest)
}

/// Where the guest's text ends that the record `line` counts, if it counts one.
fn guest_end(line: &str) -> Option<u64> {
    let counted = after_time(line)?.strip_prefix("DEBUG guest: ")?;
    let (bytes, offset) = counted.split_once(" bytes at ")?;
    let offset = offset.strip_suffix(TTY_FILE)?.strip_suffix(" of ")?;
    let (bytes, offset): (u64, u64) = (bytes.parse().ok()?, offset.parse().ok()?);
    bytes.checked_add(offset)
}

fn compose(run: String, report: &[Piece], guest: &[Piece], mut cleaner: Cleaner) -> SharedCopy {
    let mut body = format!("== {REPORT_FILE}\n");
    let reported = add_report(&mut body, report, &mut cleaner);
    add_guest_text(&mut body, guest, &reported, &mut cleaner);
    let summary = cleaner.summary(&body);
    let mut text = copy_head(&run, reported.has_end, &summary);
    text.push_str(&body);
    SharedCopy { run, summary, text }
}

/// What the report says about its run.
#[derive(Debug, Default)]
struct Reported {
    /// Whether the last record of the run is there.
    has_end: bool,
    /// Whether the host refused a part of the guest's text.
    guest_refused: bool,
    /// The number of bytes that the guest printed, as the report counts them.
    printed: u64,
}

/// Adds the report to `body`, and returns what it says about its run.
fn add_report(body: &mut String, report: &[Piece], cleaner: &mut Cleaner) -> Reported {
    let mut reported = Reported::default();
    let refusal = format!("boot log: {TTY_FILE}: ");
    // A record is never in two files, so a gap cuts no line of the report.
    add_pieces(body, report, true, |_, line, _| {
        let text = String::from_utf8_lossy(line);
        reported.has_end = is_last_record(&text);
        reported.guest_refused |= text.contains(&refusal) && text.ends_with(GOES_ON);
        reported.printed = reported.printed.max(guest_end(&text).unwrap_or_default());
        cleaner.report_line(line) + "\n"
    });
    reported
}

/// Adds the guest's text to `body`, and a note for a part that no file has.
fn add_guest_text(body: &mut String, guest: &[Piece], reported: &Reported, cleaner: &mut Cleaner) {
    body.push_str(&format!(
        "\n== {TTY_FILE}: the offset of each line, and the guest's text\n"
    ));
    let held = guest.last().map_or(0, Piece::end);
    let lost = reported.printed.saturating_sub(held);
    // Without these, the guest can print the rest of the last line later, the
    // host refused it, or the file with it is gone.
    let is_complete = reported.has_end && !reported.guest_refused && lost == 0;
    add_pieces(body, guest, is_complete, |offset, line, is_whole| {
        let text = match is_whole {
            true => cleaner.guest_line(line),
            // The line can have only a half of an identifier, which no check
            // knows.
            false => cleaner.leave_out_line(line),
        };
        format!("{offset:>10} | {text}\n")
    });
    if lost > 0 {
        // A removal of the run that stops half way leaves only some files.
        body.push_str(&format!(
            "<{lost} bytes of the log are missing here, because a file is gone>\n"
        ));
    } else if guest.iter().all(|piece| piece.bytes.is_empty()) {
        body.push_str(match guest.is_empty() {
            true => "The run has no such file.\n",
            false => "The guest printed no text.\n",
        });
    }
}

/// The head of a copy, to the line that ends it.
fn copy_head(run: &str, has_end: bool, summary: &[String]) -> String {
    let mut text = format!(
        "CellGov shared copy of a boot log, format 1\n\
         It is for another person, and it does not have all of the log.\n\
         run       {run}\n"
    );
    if !has_end {
        text.push_str(
            "end       the log has no last record: the boot still ran, was killed or crashed, or \
             the log lost its end\n",
        );
    }
    for line in summary {
        text.push_str(line);
        text.push('\n');
    }
    text.push_str("---\n");
    text
}

/// Adds each line of `pieces` to `body` as `clean` returns it, and a note for
/// each gap.
///
/// `clean` gets the offset of the line, the line, and whether it is whole. A
/// line beside a gap can lack a part. So can a last line with no line end,
/// unless `is_complete` says that the log has all of its text.
fn add_pieces(
    body: &mut String,
    pieces: &[Piece],
    is_complete: bool,
    mut clean: impl FnMut(u64, &[u8], bool) -> String,
) {
    let mut end = 0;
    for (index, piece) in pieces.iter().enumerate() {
        let starts_whole = piece.offset == end;
        if !starts_whole {
            body.push_str(&match piece.offset.checked_sub(end) {
                Some(missing) => {
                    format!("<{missing} bytes of the log are missing here, because it was cut>\n")
                }
                // No boot writes such files.
                None => "<the file before this place is too long, so it was changed>\n".to_string(),
            });
        }
        end = piece.end();
        let is_last = index + 1 == pieces.len();
        for (offset, line) in piece.lines() {
            let ends_whole = line.ends_with(b"\n") || is_last && is_complete;
            let is_whole = (starts_whole || offset != piece.offset) && ends_whole;
            body.push_str(&clean(offset, content(line), is_whole));
        }
    }
}

#[cfg(test)]
#[path = "tests/share_tests.rs"]
mod tests;
