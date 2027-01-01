//! The head of a log: what wrote it, on which host, and what it boots.

use std::time::{Duration, SystemTime};

use crate::folder::{run_label, utc_text};
use crate::folders::Folders;
use crate::lines::Program;
use crate::record::one_line;

/// The number of the format that `docs/reference/boot_log.md` describes.
/// The earlier formats:
/// - Format 1 had no mark on the bytes of guest memory.
/// - Format 2 had no `debug.log`.
/// - Format 3 had numbers with no name.
/// - Format 4 had no recent calls.
/// - Format 5 had a host time on each line, and other files.
const FORMAT: u32 = 6;
/// The last line of the head.
const END: &str = "---";
/// Stands for a value that CellGov does not know when the log starts.
const UNKNOWN: &str = "unknown";
/// What a command line starts with, in the place of the path of the program.
const PROGRAM: &str = "cellgov";

/// The name of the field for the duration of the run.
const DURATION: &str = "duration";
/// Stands for the duration of a run that did not end.
const NOT_ENDED: &str = "not ended";
/// The size of the duration, which replaces [`NOT_ENDED`].
const DURATION_BYTES: usize = 16;

/// What a boot runs. `None` is a value that the command does not know.
#[derive(Debug, Default)]
pub struct Subject {
    /// A short name for the run folder, such as the title ID.
    pub id: Option<String>,
    /// The name of the title.
    pub title: Option<String>,
    /// The version of the firmware.
    pub firmware: Option<String>,
}

impl Subject {
    /// The label of the run folder.
    pub(crate) fn label(&self) -> String {
        run_label(known(&self.id), known(&self.firmware))
    }
}

fn known(value: &Option<String>) -> &str {
    value.as_deref().unwrap_or(UNKNOWN)
}

/// The build of the program that writes a log.
#[derive(Debug, Clone, Copy, Default)]
pub struct Build {
    /// The version of its package.
    pub version: &'static str,
    /// The commit of its sources.
    pub commit: &'static str,
    /// Whether its sources differ from the commit: `yes`, `no`, or another text
    /// if the build script could not tell.
    pub changed: &'static str,
    /// Whether it has debug assertions.
    pub debug: bool,
    /// Whether it can decrypt a SELF.
    pub decrypt: bool,
}

impl Build {
    fn text(self) -> String {
        let mut text = format!("{}, commit {}", self.version, self.commit);
        text.push_str(match self.changed {
            "no" => "",
            "yes" => ", changed files",
            _ => ", changed files unknown",
        });
        text.push_str(if self.debug { ", debug" } else { ", release" });
        if self.decrypt {
            text.push_str(", decrypt");
        }
        text
    }
}

/// The system family, the processor type and the thread count. The head names
/// nothing else of the host, so that it does not tell whose log this is.
fn host_text(threads: Option<usize>) -> String {
    let threads = threads.map_or_else(|| UNKNOWN.to_string(), |count| count.to_string());
    let (system, processor) = (std::env::consts::OS, std::env::consts::ARCH);
    format!("{system} {processor}, {threads} threads")
}

/// The head of a log.
#[derive(Debug)]
pub(crate) struct Head {
    /// Its lines, each with a line end.
    pub(crate) text: String,
    /// Where the duration of the run is in `text`.
    pub(crate) duration_at: u64,
}

impl Head {
    /// The head of a run of `program` that started at `date`.
    pub(crate) fn new(
        folders: &Folders,
        date: SystemTime,
        program: &Program,
        subject: &Subject,
    ) -> Self {
        let threads = std::thread::available_parallelism().ok();
        let args = program.args.iter().skip(1);
        let args = args.map(|arg| folders.relative(arg));
        let command: Vec<String> = std::iter::once(PROGRAM.to_string()).chain(args).collect();
        let fields = [
            ("version", program.build.text()),
            ("started", utc_text(date)),
            (DURATION, duration_field(NOT_ENDED)),
            ("host", host_text(threads.map(usize::from))),
            ("command", command.join(" ")),
            ("title", folders.relative(known(&subject.title))),
            ("firmware", folders.relative(known(&subject.firmware))),
        ];
        let mut text = format!("CellGov log, format {FORMAT}\n");
        let mut duration_at = 0;
        for (name, value) in fields {
            text.push_str(&format!("{name:<9} "));
            if name == DURATION {
                duration_at = text.len() as u64;
            }
            text.push_str(&one_line(&value));
            text.push('\n');
        }
        text.push_str(END);
        text.push('\n');
        Self { text, duration_at }
    }
}

/// `text` with the size of the duration in a head.
fn duration_field(text: &str) -> String {
    format!("{text:<DURATION_BYTES$}")
}

/// The duration `time` of a run, as the head has it.
pub(crate) fn duration_text(time: Duration) -> String {
    duration_field(&format!("{:.1} s", time.as_secs_f64()))
}

#[cfg(test)]
#[path = "tests/head_tests.rs"]
mod tests;
