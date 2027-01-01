use std::collections::BTreeMap;

use cellgov_testkit::scratch::scratch_labeled;

use super::*;
use crate::folder::end_file;
use crate::memory_dump;

const KERNEL: TextSource = TextSource::Kernel;
const GAME: TextSource = TextSource::Game {
    process: Some(0x100_0300),
    channel: 0,
};

const HEAD: &str = "duration  not ended       \n";

fn create(run: &Path) -> RunFiles {
    create_down_to(run, Level::Info)
}

/// The files of a log that has the messages down to `lowest`.
fn create_down_to(run: &Path, lowest: Level) -> RunFiles {
    let head = Head {
        text: HEAD.to_owned(),
        duration_at: 10,
    };
    RunFiles::create(run, &head, lowest).expect("create the files")
}

/// The text of each file in `run`, by its name.
fn texts(run: &Path) -> BTreeMap<String, String> {
    let entries = std::fs::read_dir(run).expect("read the folder");
    let files = entries.map(|entry| entry.expect("an entry")).map(|entry| {
        let name = entry.file_name().into_string().expect("a name");
        let text = std::fs::read_to_string(entry.path()).expect("read a file");
        (name, text)
    });
    files.collect()
}

fn owned(files: &[(&str, &str)]) -> BTreeMap<String, String> {
    let files = files.iter();
    files
        .map(|(name, text)| (name.to_string(), text.to_string()))
        .collect()
}

#[test]
fn the_events_of_one_step_keep_their_order_and_each_file_has_its_own_part() {
    let scratch = scratch_labeled("log_files_order");
    let mut files = create(&scratch);
    files.message(7, Level::Info, "a: one", None, true);
    files.guest_text(7, KERNEL, b"lv2(2): x\r\n");
    files.guest_text(7, GAME, b"part");
    files.message(7, Level::Debug, "a: no debug", None, false);
    files.message(
        7,
        Level::Error,
        "a: two\n  more",
        Some("recent calls:"),
        true,
    );
    files.guest_text(7, KERNEL, b"\xff\n");
    files.guest_text(7, GAME, b" and end\nleft");
    files.guest_text(8, KERNEL, b"last");
    files.message(8, Level::Warn, "a: three", None, true);
    files.end_lines(9);
    files.aside(9, Level::Warn, "b: other thread", None);
    files.set_duration(Duration::from_millis(12_004));
    assert!(files.take_unshown().is_empty());

    let head = "duration  12.0 s          \n";
    let own = format!(
        "{head}           7 INFO  a: one\n           7 ERROR a: two\n             |   more\n\
         \x20            | recent calls:\n           8 WARN  a: three\n           \
         - WARN  b: other thread\n"
    );
    let timeline = format!(
        "{head}           7 INFO  a: one\n           7 TEXT  kernel: lv2(2): x\n           \
         7 ERROR a: two\n             |   more\n             | recent calls:\n           \
         7 TEXT  kernel: \\xff\n           7 TEXT  game, process 0x1000300: part and end\n           \
         8 WARN  a: three\n           9 TEXT  kernel: last\n           \
         9 TEXT  game, process 0x1000300: left\n"
    );
    let bytes = |name| std::fs::read(scratch.join(name)).expect("read a file");
    assert_eq!(bytes(KERNEL_FILE), b"lv2(2): x\r\n\xff\nlast");
    assert_eq!(bytes(GAME_FILE), b"part and end\nleft");
    assert_eq!(String::from_utf8(bytes(LOG_FILE)).expect("text"), own);
    assert_eq!(
        String::from_utf8(bytes(TIMELINE_FILE)).expect("text"),
        timeline
    );
    assert!(!scratch.join(MEMORY_FILE).exists());
}

#[test]
fn a_dump_of_memory_goes_to_a_file_of_its_own_whatever_the_level() {
    let scratch = scratch_labeled("log_files_memory");
    let mut files = create(&scratch);
    let text = format!("dump: 0x10: {}\nend", memory_dump(3, "00 01\n02"));
    files.message(1, Level::Info, &text, None, true);
    files.message(2, Level::Debug, &text, None, false);
    let own = format!(
        "{HEAD}           1 INFO  dump: 0x10: <3 bytes in memory.log>\n             | end\n"
    );
    let memory = |step, level| {
        format!(
            "           {step} {level} dump: 0x10: 00 01\n             | 02\n             | end\n"
        )
    };
    let memory = memory(1, "INFO ") + &memory(2, "DEBUG");
    assert_eq!(
        texts(&scratch),
        owned(&[
            (KERNEL_FILE, ""),
            (GAME_FILE, ""),
            (LOG_FILE, &own),
            (TIMELINE_FILE, &own),
            (MEMORY_FILE, &memory),
        ])
    );
}

/// Small limits, for the text `0123456789` in the first file.
const SMALL: Limits = Limits { start: 10, end: 4 };

#[test]
fn a_cut_of_the_guests_bytes_has_its_marker_in_both_logs_with_lines_at_each_level() {
    for (source, name, shown, lowest) in [
        (KERNEL, KERNEL_FILE, "kernel", Level::Warn),
        (GAME, GAME_FILE, "game, process 0x1000300", Level::Info),
        (GAME, GAME_FILE, "game, process 0x1000300", Level::Error),
    ] {
        let scratch = scratch_labeled("log_files_cut_bytes");
        let mut files = create_down_to(&scratch, lowest);
        files.limit(SMALL);
        (files.own.limits, files.timeline.limits) = (LIMITS, LIMITS);
        files.guest_text(1, source, b"0123456789");
        files.guest_text(2, source, b"abcdefg\n");
        files.guest_text(3, source, b"hijklmnop\n");
        let cut = format!("boot log: cut: {name}, limit 10 bytes");
        assert_eq!(files.take_unshown(), [cut.as_str()]);
        // The terminal has the warning whatever the level.
        let first = match lowest {
            Level::Error => String::new(),
            _ => format!("           2 WARN  {cut}\n"),
        };
        let gap = format!("           3 WARN  boot log: cut: 12 bytes dropped at 10 of {name}\n");
        let own = format!("{HEAD}{first}{gap}");
        // The line of the guest is whole in the timeline.
        let timeline = format!(
            "{HEAD}           2 TEXT  {shown}: 0123456789abcdefg\n{first}           \
             3 TEXT  {shown}: hijklmnop\n{gap}"
        );
        let texts = texts(&scratch);
        let stem = name.trim_end_matches(".tty");
        assert_eq!(texts[name], "0123456789");
        assert_eq!(texts[&format!("{stem}.end-000000000022.tty")], "lmno");
        assert_eq!(texts[&format!("{stem}.end-000000000026.tty")], "p\n");
        assert_eq!((&texts[LOG_FILE], &texts[TIMELINE_FILE]), (&own, &timeline));
    }
}

#[test]
fn a_cut_of_a_log_with_lines_has_its_marker_there_and_in_the_log_of_cellgov_at_each_level() {
    for (name, lowest) in [
        (LOG_FILE, Level::Info),
        (LOG_FILE, Level::Error),
        (TIMELINE_FILE, Level::Info),
        (TIMELINE_FILE, Level::Fatal),
        (MEMORY_FILE, Level::Info),
        (MEMORY_FILE, Level::Fatal),
    ] {
        let scratch = scratch_labeled("log_files_cut_lines");
        let mut files = create_down_to(&scratch, lowest);
        let limits = Limits {
            start: 200,
            end: 200,
        };
        match name {
            LOG_FILE => files.own.limits = limits,
            TIMELINE_FILE => files.timeline.limits = limits,
            _ => files.limits = limits,
        }
        for step in 1..=40 {
            files.message(step, Level::Info, &memory_dump(1, "00"), None, true);
        }
        assert!(files.take_unshown().is_empty());
        let texts = texts(&scratch);
        let stem = name.trim_end_matches(".log");
        let ends: Vec<&String> = texts
            .keys()
            .filter(|file| file.starts_with(&format!("{stem}.end-")))
            .collect();
        let [oldest, newest] = ends[..] else {
            panic!("two end files: {ends:?}");
        };
        let start = texts[name].len();
        let offset = oldest.trim_start_matches(&format!("{stem}.end-"));
        let offset: usize = offset.trim_end_matches(".log").parse().expect("an offset");
        let dropped = offset - start;
        let marker = format!("WARN  boot log: cut: {dropped} bytes dropped at {start} of {name}");
        let first = texts[newest].lines().next().expect("a marker");
        assert!(first.ends_with(&marker), "{first}");
        let limit = format!("WARN  boot log: cut: {name}, limit 200 bytes\n");
        let warns = lowest == Level::Info;
        assert_eq!(texts[name].ends_with(&limit), warns, "{}", texts[name]);
        if name != LOG_FILE {
            let own = &texts[LOG_FILE];
            assert_eq!(own.matches(&limit).count(), usize::from(warns), "{own}");
            assert_eq!(own.matches(&marker).count(), 1, "{own}");
        }
    }
}

#[test]
fn a_file_that_the_host_refuses_gives_one_warning_and_the_other_ones_go_on() {
    let own_cut = record(Some(1), Level::Warn, &cut_text(LOG_FILE, 10)).len();
    let ends = [
        (KERNEL_FILE, end_file(KERNEL_FILE, 10), Level::Info),
        (KERNEL_FILE, end_file(KERNEL_FILE, 10), Level::Error),
        (GAME_FILE, end_file(GAME_FILE, 10), Level::Info),
        (
            LOG_FILE,
            end_file(LOG_FILE, (HEAD.len() + own_cut) as u64),
            Level::Info,
        ),
        // The first file has no record of its cut.
        (
            LOG_FILE,
            end_file(LOG_FILE, HEAD.len() as u64),
            Level::Error,
        ),
        (MEMORY_FILE, MEMORY_FILE.to_owned(), Level::Info),
        (MEMORY_FILE, MEMORY_FILE.to_owned(), Level::Error),
    ];
    for (name, refused, lowest) in ends {
        let scratch = scratch_labeled("log_files_refused");
        // The host creates no file in the place of a folder.
        std::fs::create_dir(scratch.join(refused)).expect("create a folder");
        let mut files = create_down_to(&scratch, lowest);
        files.limit(SMALL);
        files.timeline.limits = LIMITS;
        if name != LOG_FILE {
            files.own.limits = LIMITS;
        }
        for step in 1..=2 {
            files.message(step, Level::Info, &memory_dump(1, "00"), None, true);
            for source in [KERNEL, GAME] {
                files.guest_text(step, source, b"0123456789a\n");
            }
        }
        let warning = format!("boot log: {name}: ");
        let count = |lines: &str| lines.matches(&warning).count();
        // The terminal has the warning whatever the level.
        assert_eq!(count(&files.take_unshown().join("\n")), 1, "{name}");
        let in_logs = usize::from(lowest == Level::Info);
        let read = |name| std::fs::read_to_string(scratch.join(name)).expect("read a file");
        let timeline = read(TIMELINE_FILE);
        assert_eq!(count(&timeline), in_logs, "{timeline}");
        if name != LOG_FILE {
            assert_eq!(count(&read(LOG_FILE)), in_logs, "{name}");
        }
        assert_eq!(timeline.matches("0123456789a\n").count(), 4, "{timeline}");
    }
}
