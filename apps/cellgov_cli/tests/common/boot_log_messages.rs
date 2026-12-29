//! Reads the records of a `CellGov.log` back into the printed messages.

/// The level and the text of each record of `report` after its `head` lines.
///
/// The text has no time and no level. It also has no source that the log
/// adds to a message that names none.
///
/// # Panics
///
/// Panics on a line that does not have the form of
/// `docs/reference/boot_log.md`, and on a time before the one of the last
/// record.
pub fn messages(report: &str, head: usize) -> Vec<(String, String)> {
    let mut messages: Vec<(String, String)> = Vec::new();
    let mut last = (0, 0);
    assert!(report.ends_with('\n'), "no last line end:\n{report}");
    for line in report.split_terminator('\n').skip(head) {
        assert!(!line.contains(char::is_control), "{line:?}");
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
            "ERROR" | "WARN " | "INFO " => "boot: ",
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
