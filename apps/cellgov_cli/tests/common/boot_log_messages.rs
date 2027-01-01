//! Finds the runs of a log folder, and reads the records of a `cellgov.log` or
//! a `timeline.log` back into the printed messages.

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

/// Takes the lines of the guest out of `messages`, and returns them with their
/// sources.
pub fn take_guest_lines(messages: &mut Vec<(String, String)>) -> Vec<String> {
    let lines = messages.extract_if(.., |(level, _)| level == "TEXT");
    lines.map(|(_, line)| line).collect()
}

/// Takes the last record out of `messages`, and returns how the run ended.
///
/// # Panics
///
/// Panics if the last record does not say at `INFO` how the run ended. Panics
/// if an earlier record also says it.
pub fn take_end(messages: &mut Vec<(String, String)>) -> String {
    let (level, text) = messages.pop().expect("a last record");
    assert_eq!(level, "INFO", "{text}");
    let start = "run: ended, ";
    let how = text.strip_prefix(start);
    let how = how.unwrap_or_else(|| panic!("the form of {text:?}"));
    assert!(!messages.iter().any(|(_, text)| text.starts_with(start)));
    how.to_string()
}

/// The value of each field in the head of `report`, in the order of
/// `docs/reference/boot_log.md`: the version, the start, the duration, the host,
/// the command, the title and the firmware.
///
/// # Panics
///
/// Panics if the head has another first line, another field or another order.
pub fn head(report: &str) -> [&str; 7] {
    const NAMES: [&str; 7] = [
        "version", "started", "duration", "host", "command", "title", "firmware",
    ];
    let head = report.split_once("\n---\n");
    let (head, _) = head.unwrap_or_else(|| panic!("no end of the head:\n{report}"));
    let mut lines = head.split('\n');
    assert_eq!(lines.next(), Some("CellGov log, format 6"));
    let fields: Vec<(&str, &str)> = lines
        .map(|line| line.split_at_checked(10).expect("a name and a value"))
        .collect();
    let names: Vec<&str> = fields.iter().map(|(name, _)| name.trim_end()).collect();
    assert_eq!(names, NAMES, "{report}");
    std::array::from_fn(|index| fields[index].1)
}

/// The level and the text of each record of `report` after its head. A line of
/// the guest has the level `TEXT`.
///
/// The text has no step and no level. It also has no source that the log
/// adds to a message that names none.
///
/// # Panics
///
/// Panics on a line that does not have the form of
/// `docs/reference/boot_log.md`, and on a step before the one of the previous
/// record.
pub fn messages(report: &str) -> Vec<(String, String)> {
    let mut messages: Vec<(String, String)> = Vec::new();
    let mut last = 0;
    assert!(report.ends_with('\n'), "no last line end:\n{report}");
    let head_lines = 2 + head(report).len();
    for line in report.split_terminator('\n').skip(head_lines) {
        assert!(!line.contains(char::is_control), "{line:?}");
        if let Some(further) = line.strip_prefix("             |") {
            assert!(further.is_empty() || further.starts_with(' '), "{line:?}");
            let (_, text) = messages.last_mut().expect("a record before its lines");
            text.push('\n');
            text.push_str(further.strip_prefix(' ').unwrap_or(further));
            continue;
        }
        let (step, rest) = line.split_at_checked(12).expect("a step");
        let step: u64 = step
            .trim_start()
            .parse()
            .unwrap_or_else(|e| panic!("the step of {line:?}: {e}"));
        assert!(last <= step, "{line:?} is before {last:?}");
        last = step;
        let rest = rest.strip_prefix(' ').expect("a space after the step");
        let (level, text) = rest.split_at(5);
        let source = match level {
            "FATAL" | "ERROR" | "WARN " | "INFO " => "boot: ",
            "DEBUG" => "debug: ",
            "TRACE" => "trace: ",
            "TEXT " => "",
            _ => panic!("the level of {line:?}"),
        };
        assert!(text.is_empty() || text.starts_with(' '), "{line:?}");
        let text = text.strip_prefix(' ').unwrap_or(text);
        let text = text.strip_prefix(source).unwrap_or(text);
        messages.push((level.trim_end().to_string(), text.to_string()));
    }
    messages
}
