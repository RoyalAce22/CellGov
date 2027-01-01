//! Compares the log files of two runs, without the heads.

use std::path::Path;

/// The names of the files in `run`, sorted.
fn names(run: &Path) -> Vec<String> {
    let entries = std::fs::read_dir(run).unwrap_or_else(|e| panic!("read {}: {e}", run.display()));
    let mut names: Vec<String> = entries
        .map(|entry| entry.expect("an entry").file_name())
        .map(|name| name.into_string().expect("a UTF-8 name"))
        .collect();
    names.sort();
    names
}

/// The lines of the file `name` in `run` that a comparison reads, and how many
/// lines of the head come before them.
fn lines(run: &Path, name: &str) -> (usize, Vec<String>) {
    const HEAD_END: &str = "---";
    let path = run.join(name);
    let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    // An escape keeps two different bytes different in the text.
    let mut lines: Vec<String> = bytes
        .split(|byte| *byte == b'\n')
        .map(|line| line.escape_ascii().to_string())
        .collect();
    let mut head = 0;
    if ["cellgov.log", "timeline.log"].contains(&name) {
        let end = lines.iter().position(|line| line == HEAD_END);
        head = 1 + end.unwrap_or_else(|| panic!("no end of the head: {}", path.display()));
        lines.drain(..head);
    }
    (head, lines)
}

/// Checks that the runs `first` and `second` of the case `row` wrote the same
/// files. Only the heads of `cellgov.log` and `timeline.log` can differ.
///
/// # Panics
///
/// Panics if one run lacks a file of the other. Panics at the first line that
/// differs, with the name of its file.
pub fn assert_same_logs(row: &str, first: &Path, second: &Path) {
    assert_ne!(first, second, "{row}: one run");
    let files = names(first);
    assert_eq!(files, names(second), "{row}: the files");
    for name in ["cellgov.log", "game.tty", "kernel.tty", "timeline.log"] {
        assert!(files.iter().any(|file| file == name), "{row}: no {name}");
    }
    for name in &files {
        let ((head, left), (_, right)) = (lines(first, name), lines(second, name));
        for index in 0..left.len().max(right.len()) {
            let (left, right) = (left.get(index), right.get(index));
            assert!(
                left == right,
                "{row}: {name} differs at line {}:\n  first:  {}\n  second: {}",
                head + index + 1,
                left.map_or("no line", |line| line),
                right.map_or("no line", |line| line),
            );
        }
    }
}
