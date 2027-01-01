//! The head of a log: what wrote it, on which host, and what it boots.

use std::path::PathBuf;
use std::time::SystemTime;

use crate::folder::{run_label, utc_text};
use crate::lines::Program;
use crate::mask::Mask;

/// The number of the format that `docs/reference/boot_log.md` describes.
/// The earlier formats:
/// - Format 1 had no mark on the bytes of guest memory.
/// - Format 2 had no `debug.log`.
/// - Format 3 had numbers with no name.
/// - Format 4 had no recent calls.
pub(crate) const FORMAT: u32 = 5;
/// The first line of a log, up to the number of its format.
const FIRST: &str = "CellGov log, format ";
/// The last line of the head.
const END: &str = "---";
/// Stands for a value that CellGov does not know when the log starts.
const UNKNOWN: &str = "unknown";

/// What a boot runs. `None` is a value that the command does not know.
#[derive(Debug, Default)]
pub struct Subject {
    /// A short name for the run folder, such as the title ID.
    pub id: Option<String>,
    /// The name of the title.
    pub title: Option<String>,
    /// The version of the firmware.
    pub firmware: Option<String>,
    /// The host paths of the boot that are not on the command line. The log
    /// hides them as it hides a path of the command line.
    pub paths: Vec<PathBuf>,
}

impl Subject {
    /// The label of the run folder. It hides what the head hides.
    pub(crate) fn label(&self, mask: &Mask) -> String {
        run_label(&shown(mask, &self.id), &shown(mask, &self.firmware))
    }
}

/// The value `known` as the log holds it.
fn shown(mask: &Mask, known: &Option<String>) -> String {
    match known {
        Some(text) => mask.line(text),
        None => UNKNOWN.to_string(),
    }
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

/// The format of the log that starts with `line`, or `None` if the line names
/// none. The oldest logs have no such line.
pub(crate) fn format_of(line: &[u8]) -> Option<u32> {
    let line = std::str::from_utf8(line).ok()?;
    line.strip_prefix(FIRST)?.parse().ok()
}

/// The lines of the head of a run of `program` that started at `date`.
pub(crate) fn lines(
    mask: &Mask,
    date: SystemTime,
    program: &Program,
    subject: &Subject,
) -> Vec<String> {
    let threads = std::thread::available_parallelism().ok();
    let fields = [
        ("version", program.build.text()),
        ("started", utc_text(date)),
        ("host", host_text(threads.map(usize::from))),
        ("command", mask.command(&program.command.args)),
        ("title", shown(mask, &subject.title)),
        ("firmware", shown(mask, &subject.firmware)),
    ];
    let mut lines = vec![format!("{FIRST}{FORMAT}")];
    lines.extend(fields.map(|(name, value)| format!("{name:<9} {value}")));
    lines.push(END.to_string());
    lines
}

#[cfg(test)]
#[path = "tests/head_tests.rs"]
mod tests;
