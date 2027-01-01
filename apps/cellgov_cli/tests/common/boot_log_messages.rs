//! Finds the runs of a log folder, and reads the records of a `debug.log`
//! back into the printed messages.

use std::path::{Path, PathBuf};

/// The run folders of the log folder `log`, oldest first.
///
/// # Panics
///
/// Panics if the host does not list `log`.
pub fn run_folders(log: &Path) -> Vec<PathBuf> {
    let entries = std::fs::read_dir(log).unwrap_or_else(|e| panic!("read {}: {e}", log.display()));
    let paths = entries.map(|entry| entry.expect("an entry").path());
    let mut runs: Vec<PathBuf> = paths.filter(|path| path.is_dir()).collect();
    runs.sort();
    runs
}

/// Takes the records of the guest's text out of `messages`, and returns the
/// bytes of `tty` that each of them names.
///
/// # Panics
///
/// Panics if a record of the guest's text has another form or a level other
/// than `DEBUG`. Panics if the records do not name each byte of `tty` one time,
/// in order.
pub fn take_guest_prints<'a>(messages: &mut Vec<(String, String)>, tty: &'a [u8]) -> Vec<&'a [u8]> {
    let mut parts = Vec::new();
    let mut next = 0;
    messages.retain(|(level, text)| {
        let Some(place) = text.strip_prefix("guest: ") else {
            return true;
        };
        let place = place.strip_suffix(" of TTY.log");
        let numbers = place.and_then(|place| place.split_once(" bytes at "));
        let (bytes, offset) = numbers.unwrap_or_else(|| panic!("the form of {text:?}"));
        let number = |digits: &str| -> usize {
            digits
                .parse()
                .unwrap_or_else(|e| panic!("a number of {text:?}: {e}"))
        };
        assert_eq!((level.as_str(), number(offset)), ("DEBUG", next), "{text}");
        let start = next;
        next += number(bytes);
        assert!(start < next && next <= tty.len(), "{text}: {}", tty.len());
        parts.push(&tty[start..next]);
        false
    });
    assert_eq!(next, tty.len(), "text with no record");
    parts
}

/// Takes the last record out of `messages`, and returns how the run ended,
/// without the time that it took.
///
/// # Panics
///
/// Panics if the last record does not say at `INFO` how the run ended. Panics
/// if an earlier record also says it.
pub fn take_end(messages: &mut Vec<(String, String)>) -> String {
    let (level, text) = messages.pop().expect("a last record");
    assert_eq!(level, "INFO", "{text}");
    let start = "run: ended, ";
    let end = text
        .strip_prefix(start)
        .and_then(|end| end.rsplit_once(", "));
    let (how, time) = end.unwrap_or_else(|| panic!("the form of {text:?}"));
    let seconds = time.strip_suffix(" s").expect("a unit");
    let _: f64 = seconds.parse().expect("a time");
    assert!(!messages.iter().any(|(_, text)| text.starts_with(start)));
    how.to_string()
}

/// The value of each field in the head of `report`, in the order of
/// `docs/reference/boot_log.md`: the version, the start, the host, the
/// command, the title and the firmware.
///
/// # Panics
///
/// Panics if the head has another first line, another field or another order.
pub fn head(report: &str) -> [&str; 6] {
    const NAMES: [&str; 6] = ["version", "started", "host", "command", "title", "firmware"];
    let head = report.split_once("\n---\n");
    let (head, _) = head.unwrap_or_else(|| panic!("no end of the head:\n{report}"));
    let mut lines = head.split('\n');
    assert_eq!(lines.next(), Some("CellGov log, format 3"));
    let fields: Vec<(&str, &str)> = lines
        .map(|line| line.split_at_checked(10).expect("a name and a value"))
        .collect();
    let names: Vec<&str> = fields.iter().map(|(name, _)| name.trim_end()).collect();
    assert_eq!(names, NAMES, "{report}");
    std::array::from_fn(|index| fields[index].1)
}

/// `line`, with each mark of guest memory replaced by the text that the mark
/// shows.
///
/// # Panics
///
/// Panics on a mark with no number or no end.
fn as_printed(line: &str) -> String {
    let mut texts = line.split("<bytes ");
    let mut out = texts.next().unwrap_or_default().to_string();
    for text in texts {
        let (count, text) = text.split_once(": ").expect("a number of bytes");
        let _: u64 = count.parse().expect("a number");
        let (shown, after) = text.split_once('>').expect("the end of a mark");
        out.push_str(&shown.replace("\\x3e", ">"));
        out.push_str(after);
    }
    out
}

/// The level and the text of each record of `report` after its head.
///
/// The text has no time and no level. It also has no source that the log
/// adds to a message that names none, and no mark of guest memory.
///
/// # Panics
///
/// Panics on a line that does not have the form of
/// `docs/reference/boot_log.md`, and on a time before the one of the previous
/// record.
pub fn messages(report: &str) -> Vec<(String, String)> {
    let mut messages: Vec<(String, String)> = Vec::new();
    let mut last = (0, 0);
    assert!(report.ends_with('\n'), "no last line end:\n{report}");
    let head_lines = 2 + head(report).len();
    for line in report.split_terminator('\n').skip(head_lines) {
        assert!(!line.contains(char::is_control), "{line:?}");
        let line = as_printed(line);
        if let Some(further) = line.strip_prefix("             |") {
            assert!(further.is_empty() || further.starts_with(' '), "{line:?}");
            let (_, text) = messages.last_mut().expect("a record before its lines");
            text.push('\n');
            text.push_str(further.strip_prefix(' ').unwrap_or(further));
            continue;
        }
        let (seconds, rest) = line.split_once('.').expect("a time");
        assert!(seconds.len() >= 5, "{line:?}");
        let (micros, rest) = rest.split_at(6);
        let number = |text: &str| -> u64 {
            text.parse()
                .unwrap_or_else(|e| panic!("the time of {line:?}: {e}"))
        };
        let time = (number(seconds.trim_start()), number(micros));
        assert!(last <= time, "{line:?} is before {last:?}");
        last = time;
        let rest = rest.strip_prefix(' ').expect("a space after the time");
        let (level, text) = rest.split_at(5);
        let source = match level {
            "FATAL" | "ERROR" | "WARN " | "INFO " => "boot: ",
            "DEBUG" => "debug: ",
            "TRACE" => "trace: ",
            _ => panic!("the level of {line:?}"),
        };
        assert!(text.is_empty() || text.starts_with(' '), "{line:?}");
        let text = text.strip_prefix(' ').unwrap_or(text);
        let text = text.strip_prefix(source).unwrap_or(text);
        messages.push((level.trim_end().to_string(), text.to_string()));
    }
    messages
}
