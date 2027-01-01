use cellgov_testkit::scratch::scratch_labeled;

use super::*;
use crate::folder::{GAME_FILE, LOG_FILE, TIMELINE_FILE};

/// The name and the bytes of each file in `run`, sorted by the name.
fn files(run: &Path) -> Vec<(String, String)> {
    let mut files: Vec<(String, String)> = std::fs::read_dir(run)
        .expect("read the folder")
        .map(|entry| entry.expect("an entry"))
        .map(|entry| {
            let name = entry.file_name().into_string().expect("a name");
            let text = std::fs::read_to_string(entry.path()).expect("read a file");
            (name, text)
        })
        .collect();
    files.sort();
    files
}

fn owned(files: &[(&str, &str)]) -> Vec<(String, String)> {
    let owned = files
        .iter()
        .map(|(name, text)| (name.to_string(), text.to_string()));
    owned.collect()
}

#[test]
fn a_log_keeps_its_first_bytes_and_its_last_ones_and_counts_what_is_between() {
    let scratch = scratch_labeled("boot_log_capped");
    let limits = Limits { start: 9, end: 4 };
    let mut file = LogFile::create(&scratch, GAME_FILE, limits).expect("create it");
    let start = "\x1b\x001234567";
    let gap = |bytes| Some(Gap { at: 9, bytes });
    // The files stand like this while the boot runs, so a killed boot leaves
    // them.
    type Row<'a> = (&'a str, &'a [(&'a str, &'a str)], Option<Gap>);
    let rows: [Row<'_>; 7] = [
        ("\x1b\x00123", &[("game.tty", "\x1b\x00123")], None),
        ("4567", &[("game.tty", start)], None),
        ("", &[("game.tty", start)], None),
        (
            "8",
            &[("game.end-000000000009.tty", "8"), ("game.tty", start)],
            None,
        ),
        (
            "9abcd",
            &[
                ("game.end-000000000009.tty", "89ab"),
                ("game.end-000000000013.tty", "cd"),
                ("game.tty", start),
            ],
            None,
        ),
        (
            "efg",
            &[
                ("game.end-000000000013.tty", "cdef"),
                ("game.end-000000000017.tty", "g"),
                ("game.tty", start),
            ],
            gap(4),
        ),
        // One write can pass more than one end file.
        (
            "hijklmnopqrs",
            &[
                ("game.end-000000000025.tty", "opqr"),
                ("game.end-000000000029.tty", "s"),
                ("game.tty", start),
            ],
            gap(16),
        ),
    ];
    for (text, expected, missing) in rows {
        file.write(text.as_bytes()).expect("write it");
        assert_eq!(files(&scratch), owned(expected), "{text}");
        assert_eq!(file.gap(), missing, "{text}");
        assert_eq!(file.is_cut(), expected.len() > 1, "{text}");
    }
    assert_eq!(file.taken(), 30);
    assert_eq!(
        file.gap().expect("a gap").text(GAME_FILE),
        "boot log: cut: 16 bytes dropped at 9 of game.tty"
    );
}

/// A host that gives these answers to the writes, in order.
struct Host {
    answers: std::vec::IntoIter<io::Result<usize>>,
    took: Vec<u8>,
}

impl Write for Host {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let count = self.answers.next().expect("one more write")?;
        self.took.extend(&bytes[..count]);
        Ok(count)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// A log whose first file, and each later file, the host refuses.
fn refused_log(run: &Path) -> LogFile {
    let path = run.join("read_only");
    std::fs::write(&path, "").expect("write a file");
    LogFile {
        run: run.join("no folder"),
        name: LOG_FILE,
        limits: Limits { start: 8, end: 8 },
        part: Part {
            file: File::open(&path).expect("open it"),
            taken: 0,
        },
        before: 0,
        start: None,
        ends: VecDeque::new(),
        refused: false,
    }
}

#[test]
fn a_file_that_refuses_bytes_gives_the_error_one_time() {
    let scratch = scratch_labeled("boot_log_refused");
    let mut file = refused_log(&scratch);
    assert!(file.write(b"1").is_err());
    assert!(file.write(b"2").is_ok());
    assert_eq!(file.taken(), 0);

    // The host refuses the first end file.
    let mut file = refused_log(&scratch);
    file.part.taken = 8;
    let refused = file.write(b"1").expect_err("no folder for it");
    assert_eq!(refused.kind(), io::ErrorKind::NotFound);
    assert!(file.write(b"2").is_ok());
    assert!(!file.is_cut());

    // The host refuses the record that says where the file is cut.
    let mut file = refused_log(&scratch);
    assert!(file.write_whole(0, "a text past the cap\n", true).is_err());
    assert!(file.write_whole(0, "a text past the cap\n", true).is_ok());
    assert!(file.overwrite(0, b"1").is_ok());

    // The host takes a write in parts, and an interrupted write goes on.
    let refusals: [(io::Result<usize>, io::ErrorKind); 2] = [
        (Ok(0), io::ErrorKind::WriteZero),
        (
            Err(io::ErrorKind::StorageFull.into()),
            io::ErrorKind::StorageFull,
        ),
    ];
    for (refusal, kind) in refusals {
        let interrupted = Err(io::ErrorKind::Interrupted.into());
        let answers = vec![Ok(1), Ok(2), interrupted, Ok(2), refusal];
        let mut part = Part {
            file: Host {
                answers: answers.into_iter(),
                took: Vec::new(),
            },
            taken: 0,
        };
        part.write(b"123").expect("the host takes it");
        let refused = part.write(b"4567").expect_err("the host refuses it");
        assert_eq!(refused.kind(), kind);
        assert_eq!((part.taken, &part.file.took[..]), (5, &b"12345"[..]));
    }
}

#[test]
fn an_end_file_that_the_host_does_not_remove_ends_the_log() {
    let scratch = scratch_labeled("boot_log_kept_end");
    let limits = Limits { start: 1, end: 1 };
    let mut file = LogFile::create(&scratch, GAME_FILE, limits).expect("create it");
    file.write(b"012").expect("write it");
    // The host removes no folder in the place of a file.
    let oldest = scratch.join("game.end-000000000001.tty");
    std::fs::remove_file(&oldest).expect("remove a file");
    std::fs::create_dir(&oldest).expect("create a folder");
    assert!(file.write(b"3").is_err());
    assert!(file.write(b"4").is_ok());
    assert_eq!((file.taken(), file.gap()), (3, None));
    // An end file that the user removed is no refusal.
    std::fs::remove_dir(&oldest).expect("remove a folder");
    file.refused = false;
    file.write(b"3").expect("write it");
    assert_eq!(file.gap(), Some(Gap { at: 1, bytes: 1 }));
}

/// The length of a record of `a: ` and `text` more bytes, with its line end.
const fn record_bytes(text: usize) -> usize {
    "           0 INFO  a: \n".len() + text
}

#[test]
fn a_cut_log_has_each_record_whole_and_says_what_is_missing() {
    const END: usize = 200;
    let scratch = scratch_labeled("boot_log_records");
    let cap = 2 * record_bytes(3) + record_bytes(0);
    let limits = Limits {
        start: cap as u64,
        end: END as u64,
    };
    let mut log = LogFile::create(&scratch, TIMELINE_FILE, limits).expect("create it");
    let mut add = |step: u64, text: &str| {
        let text = record(Some(step), Level::Info, &format!("a: {text}"));
        log.write_whole(step, &text, true)
            .expect("write the record");
    };
    add(1, "one");
    add(2, "two");
    let whole = "           1 INFO  a: one\n           2 INFO  a: two\n";
    assert_eq!(files(&scratch), owned(&[(TIMELINE_FILE, whole)]));
    // The first line of this record would fit in the first file.
    add(3, "\n");
    let start =
        format!("{whole}           3 WARN  boot log: cut: timeline.log, limit {cap} bytes\n");
    let ends = [0, 1, 2].map(|end| end_file(TIMELINE_FILE, (start.len() + end * END) as u64));
    let third = "           3 INFO  a: \n             |\n";
    assert_eq!(
        files(&scratch),
        owned(&[(&ends[0], third), (TIMELINE_FILE, &start)])
    );
    // The next two records fill two end files to the last byte.
    let x = "x".repeat(END - third.len() - record_bytes(0));
    let y = "y".repeat(END - record_bytes(0));
    add(4, &x);
    add(5, &y);
    let first = format!("{third}           4 INFO  a: {x}\n");
    let second = format!("           5 INFO  a: {y}\n");
    assert_eq!(
        files(&scratch),
        owned(&[
            (&ends[0], &first),
            (&ends[1], &second),
            (TIMELINE_FILE, &start)
        ])
    );
    add(6, "stopped");
    let last = format!(
        "           6 WARN  boot log: cut: {END} bytes dropped at {} of timeline.log\n           \
         6 INFO  a: stopped\n",
        start.len()
    );
    assert_eq!(
        files(&scratch),
        owned(&[
            (&ends[1], &second),
            (&ends[2], &last),
            (TIMELINE_FILE, &start)
        ])
    );
    // A record that no end file has room for is whole too.
    let long = "z".repeat(3 * END);
    add(7, &long);
    let (_, newest) = files(&scratch).swap_remove(1);
    assert!(newest.ends_with(&format!("           7 INFO  a: {long}\n")));
}
