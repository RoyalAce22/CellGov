use std::collections::BTreeMap;
use std::io::Write as _;

use cellgov_testkit::scratch::scratch_labeled;
use flate2::write::GzEncoder;

use super::*;
use crate::folder::end_file;

const RUN: &str = "20261225T120626.345Z-t-fw1.00-p1";
const HEAD: &str = "CellGov log, format 3\ncommand   cellgov boot run\n---\n";
const END: &str = "    0.500000 INFO  run: ended, exit 0, 0.5 s\n";

fn gzip(bytes: &[u8]) -> Vec<u8> {
    let mut encoder = GzEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(bytes).expect("compress");
    encoder.finish().expect("compress")
}

/// Copies a run as a command with no arguments does.
fn share_plain(log_dir: &Path, run: Option<&str>, store: &Path) -> Result<SharedCopy, ShareError> {
    share(log_dir, run, store, &[], &CommandLine::default())
}

/// Writes the run [`RUN`] with these `files` in `log_dir`.
fn write_run(log_dir: &Path, files: &[(&str, &[u8])]) -> PathBuf {
    let run = log_dir.join(RUN);
    std::fs::create_dir_all(&run).expect("create the run");
    for (name, bytes) in files {
        std::fs::write(run.join(name), bytes).expect("write a file");
    }
    run
}

fn files(run: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let entries = std::fs::read_dir(run).expect("list the run");
    let paths = entries.map(|entry| entry.expect("an entry").path());
    paths
        .map(|path| (path.clone(), std::fs::read(path).expect("read a file")))
        .collect()
}

/// The parts of the copy after its head.
fn body(copy: &SharedCopy) -> &str {
    let (_, body) = copy.text.split_once("\n---\n== ").expect("a head");
    body
}

#[test]
fn a_copy_has_the_report_and_the_guests_text_of_each_form_of_a_run() {
    let scratch = scratch_labeled("boot_log_share");
    let report = |rest: &str| format!("{HEAD}{rest}");
    let (whole, killed) = (report(END), report("    0.1 INFO  a: <bytes 4: 0x6"));
    let tty_head = "TTY.log: the offset of each line, and the guest's text\n";
    let report_end = end_file(DEBUG_FILE, whole.len() as u64 + 7);
    let guest: [&[u8]; 3] = [
        b"one\nPSID 7A6B5C",
        b"1A2B3C\nfour\nMAC 02:1",
        b"1:22:33:44:55\n",
    ];
    // The first file has 15 bytes, so 13 are missing before the end files.
    let ends = [28, 28 + guest[1].len() as u64].map(|offset| end_file(TTY_FILE, offset));
    let packed = ends.each_ref().map(|name| format!("{name}.gz"));
    let zipped = [gzip(whole.as_bytes()), gzip(guest[0]), gzip(guest[1])];
    let cut_text = format!(
        "{tty_head}         0 | one\n         4 | <line of 11 bytes: left out>\n\
         <13 bytes of the log are missing here, because it was cut>\n\
         \x20       28 | <line of 6 bytes: left out>\n        35 | four\n        40 | MAC <mac>\n"
    );
    type Files<'a> = Vec<(&'a str, &'a [u8])>;
    let quoted = report("    0.1 TRACE trace: -> tty: <bytes 26:  INFO  run: ended, exit 0>\n");
    let refused = "    0.1 WARN  boot log: TTY.log: no space\n";
    let refused = report(&format!("{refused}{END}"));
    // A refusal of another file says nothing about the guest's text, and
    // neither does a message that quotes the refusal.
    let other = "    0.1 WARN  boot log: older runs: no space\n    \
                 0.1 INFO  a: boot log: TTY.log: no space\n";
    let other = report(&format!("{other}{END}"));
    let counted = "    0.1 DEBUG guest: 28 bytes at 2 of TTY.log\n";
    let lost = report(&format!("{counted}{END}"));
    // These two end files do not fit the first file, which has 4 bytes.
    let changed = [2, u64::MAX].map(|offset| end_file(TTY_FILE, offset));
    let rows: [(&str, Files<'_>, String, bool); 11] = [
        (
            "a whole run",
            vec![(DEBUG_FILE, whole.as_bytes()), (TTY_FILE, b"a\n\nb")],
            format!("{DEBUG_FILE}\n{whole}\n== {tty_head}         0 | a\n         2 | \n         3 | b\n"),
            true,
        ),
        (
            "a cut run",
            vec![
                (DEBUG_FILE, whole.as_bytes()),
                (&report_end, END.as_bytes()),
                (TTY_FILE, guest[0]),
                (&ends[0], guest[1]),
                (&ends[1], guest[2]),
            ],
            format!(
                "{DEBUG_FILE}\n{whole}<7 bytes of the log are missing here, because it was cut>\n\
                 {END}\n== {cut_text}"
            ),
            true,
        ),
        (
            "a compressed cut run",
            vec![
                ("debug.log.gz", &zipped[0]),
                ("TTY.log.gz", &zipped[1]),
                (&packed[0], &zipped[2]),
                (&ends[1], guest[2]),
                ("TTY.log.p1.gz.part", b"half"),
                ("notes.txt", b"mine"),
            ],
            format!("{DEBUG_FILE}\n{whole}\n== {cut_text}"),
            true,
        ),
        (
            "a killed run with no text",
            vec![(DEBUG_FILE, killed.as_bytes()), (TTY_FILE, b"")],
            format!(
                "{DEBUG_FILE}\n{HEAD}    0.1 INFO  a: <bytes 4: left out>\n\n== {tty_head}\
                 The guest printed no text.\n"
            ),
            false,
        ),
        (
            "a run with no end whose last record quotes the guest",
            vec![(DEBUG_FILE, quoted.as_bytes()), (TTY_FILE, b"one\n7A6B5C")],
            format!(
                "{DEBUG_FILE}\n{HEAD}    0.1 TRACE trace: -> tty: <bytes 26: left out>\n\n\
                 == {tty_head}         0 | one\n         4 | <line of 6 bytes: left out>\n"
            ),
            false,
        ),
        (
            "a run whose text the host refused",
            vec![
                (DEBUG_FILE, refused.as_bytes()),
                (TTY_FILE, b"one\n7A6B5C"),
            ],
            format!(
                "{DEBUG_FILE}\n{refused}\n== {tty_head}         0 | one\n         \
                 4 | <line of 6 bytes: left out>\n"
            ),
            true,
        ),
        (
            "a run whose host refused another file",
            vec![(DEBUG_FILE, other.as_bytes()), (TTY_FILE, b"one\nb")],
            format!("{DEBUG_FILE}\n{other}\n== {tty_head}         0 | one\n         4 | b\n"),
            true,
        ),
        (
            "a run that lost its end files",
            vec![(DEBUG_FILE, lost.as_bytes()), (TTY_FILE, b"one\n7A6B5C")],
            format!(
                "{DEBUG_FILE}\n{lost}\n== {tty_head}         0 | one\n         \
                 4 | <line of 6 bytes: left out>\n\
                 <20 bytes of the log are missing here, because a file is gone>\n"
            ),
            true,
        ),
        (
            "a run with files that someone changed",
            vec![
                (DEBUG_FILE, whole.as_bytes()),
                (TTY_FILE, b"one\n"),
                (&changed[0], b"x\ntwo\n"),
                (&changed[1], b"y\n"),
            ],
            format!(
                "{DEBUG_FILE}\n{whole}\n== {tty_head}         0 | one\n\
                 <the file before this place is too long, so it was changed>\n         \
                 2 | <line of 1 bytes: left out>\n         4 | two\n\
                 <{} bytes of the log are missing here, because it was cut>\n\
                 {} | <line of 1 bytes: left out>\n",
                u64::MAX - 8,
                u64::MAX
            ),
            true,
        ),
        (
            "a run with no file for the text",
            vec![(DEBUG_FILE, whole.as_bytes())],
            format!("{DEBUG_FILE}\n{whole}\n== {tty_head}The run has no such file.\n"),
            true,
        ),
        (
            "a log that stopped half way in its compression",
            vec![
                (DEBUG_FILE, whole.as_bytes()),
                ("debug.log.gz", &zipped[0]),
                (TTY_FILE, b"a"),
            ],
            format!("{DEBUG_FILE}\n{whole}\n== {tty_head}         0 | a\n"),
            true,
        ),
    ];
    for (index, (row, logs, expected, has_end)) in rows.into_iter().enumerate() {
        let log_dir = scratch.join(index.to_string());
        let run = write_run(&log_dir, &logs);
        let before = files(&run);
        let copy = share_plain(&log_dir, None, &scratch).expect(row);
        assert_eq!(copy.run, RUN, "{row}");
        assert_eq!(body(&copy), expected, "{row}");
        let no_end = "\nend       the log has no last record: the boot still ran, was killed or \
                      crashed, or the log lost its end\n";
        let says_no_end = copy.text.contains(no_end);
        assert_eq!(says_no_end, !has_end, "{row}");
        for line in &copy.summary {
            assert!(copy.text.contains(&format!("\n{line}\n")), "{row}: {line}");
        }
        assert_eq!(files(&run), before, "{row}");
    }
}

#[test]
fn a_copy_hides_the_users_of_the_console_and_the_identity_of_the_command() {
    let scratch = scratch_labeled("boot_log_share_users");
    let log = scratch.join("log");
    let report = format!("{HEAD}{END}");
    // No word here is a likely account name, because the copy hides such a name.
    let text =
        b"slot Example Player\nslot example_two\nslot three\nslot 132,0x8,02:00:00:00:00:AB\n";
    write_run(&log, &[(DEBUG_FILE, report.as_bytes()), (TTY_FILE, text)]);
    let users = ["Example Player", "example_two"].map(str::to_string);
    let command = CommandLine {
        identities: vec!["132,0x8,02:00:00:00:00:AB".to_string()],
        ..CommandLine::default()
    };
    let copy = share(&log, Some(RUN), &scratch, &users, &command).expect("copy the run");
    let guest = body(&copy)
        .split_once("guest's text\n")
        .expect("the text")
        .1;
    let expected = concat!(
        "         0 | slot <user>\n",
        "        20 | slot <user>\n",
        "        37 | slot three\n",
        "        48 | slot <console-identity>\n",
    );
    assert_eq!(guest, expected);
}

#[test]
fn a_run_that_the_command_cannot_check_gives_no_copy() {
    let scratch = scratch_labeled("boot_log_share_refused");
    let format = |first: &str| format!("{first}\n---\n");
    let (old, brief, new) = (
        format("CellGov log, format 1"),
        format("CellGov log, format 2"),
        format("CellGov log, format 4"),
    );
    let oldest = format("command: cellgov boot run");
    let zipped = gzip(HEAD.as_bytes());
    let end = end_file(DEBUG_FILE, 100);
    type Files<'a> = &'a [(&'a str, &'a [u8])];
    let older = "a log of an older format does not mark the bytes of guest memory";
    let rows: [(&str, Option<&str>, Files<'_>, &str); 8] = [
        (
            "format 1",
            None,
            &[(DEBUG_FILE, old.as_bytes())],
            "has format 1, and",
        ),
        (
            "format 2, which has no debug log",
            None,
            &[("CellGov.log", brief.as_bytes()), (TTY_FILE, b"a")],
            "has no debug.log, so nothing says what its files hold. An older CellGov writes none. \
             Boot again, and copy the new run",
        ),
        (
            "a later format",
            None,
            &[(DEBUG_FILE, new.as_bytes())],
            "has format 4, and",
        ),
        (
            "no format",
            None,
            &[(DEBUG_FILE, oldest.as_bytes())],
            "has no format number, and",
        ),
        ("no report", None, &[(TTY_FILE, b"a")], "has no debug.log"),
        (
            "a report with no first file",
            None,
            &[(TTY_FILE, b"a"), (&end, HEAD.as_bytes())],
            "has no debug.log",
        ),
        (
            "a damaged gzip file",
            None,
            &[("debug.log.gz", &zipped[..zipped.len() - 9])],
            "debug.log: ",
        ),
        (
            "another run",
            Some("../boot"),
            &[(DEBUG_FILE, HEAD.as_bytes())],
            "no run has the name ../boot",
        ),
    ];
    for (index, (row, run, logs, expected)) in rows.into_iter().enumerate() {
        let log_dir = scratch.join(index.to_string());
        write_run(&log_dir, logs);
        let refused = share_plain(&log_dir, run, &scratch).expect_err(row);
        let text = refused.to_string();
        assert!(text.contains(expected), "{row}: {text}");
        let is_format = matches!(refused, ShareError::Format { .. });
        assert_eq!(
            text.to_lowercase().contains(older),
            is_format,
            "{row}: {text}"
        );
    }
    let nothing = share_plain(&scratch.join("none"), None, &scratch);
    assert!(
        matches!(nothing, Err(ShareError::NoRun { .. })),
        "{nothing:?}"
    );
}
