use std::path::PathBuf;

use cellgov_testkit::scratch::scratch_labeled;

use super::*;
use crate::ending::close;
use crate::folder::{GAME_FILE, KERNEL_FILE, LOG_FILE, TIMELINE_FILE};
use crate::recent::recent_calls;

/// More than the compression of a small log takes, and less than the time after
/// which the gate stops a test.
const LIMIT: Duration = Duration::from_secs(8);
/// The time between two looks at a folder.
const POLL: Duration = Duration::from_millis(5);

/// The entries of `dir`, sorted.
fn entries(dir: &Path) -> Vec<PathBuf> {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)
        .expect("read the folder")
        .map(|entry| entry.expect("an entry").path())
        .collect();
    entries.sort();
    entries
}

/// The log of the process belongs to one test at a time.
static ONE_LOG: Mutex<()> = Mutex::new(());

#[test]
fn a_log_holds_the_guests_bytes_and_each_line_from_the_hold_to_the_close() {
    let _one = ONE_LOG.lock().unwrap_or_else(PoisonError::into_inner);
    let scratch = scratch_labeled("boot_log_lines");
    let dir = scratch.join("log");

    // A command with no log.
    copy(Level::Warn, "test: before");
    let kernel = scratch.join("lv2_kernel.self");
    let subject = Subject {
        id: Some("a title".to_owned()),
        title: Some(format!("the kernel {}", kernel.display())),
        firmware: Some("4.93".to_owned()),
    };
    let program = Program::default();
    let no_start = || panic!("no log is open");
    assert!(open(&dir, &subject, &program, Level::Info, no_start).is_none());
    assert!(!dir.exists());

    // A folder that the host refuses: the boot goes on without a log.
    let file = scratch.join("file");
    std::fs::write(&file, "").expect("write a file");
    hold(show);
    assert!(open(&file, &subject, &program, Level::Info, no_start).is_none());
    copy(Level::Info, "test: no log takes this");
    close(0, false);

    // Two runs that ended, each with a large log.
    let old = [1, 2].map(|seconds| {
        let start = SystemTime::UNIX_EPOCH + Duration::from_secs(seconds);
        let run = RunFolder::create(&dir, start, "t-fw1.00", 1).expect("create a run");
        std::fs::write(run.path.join(GAME_FILE), vec![0; 1 << 20]).expect("write a log");
        run.path.clone()
    });

    hold(show);
    copy(Level::Warn, &format!("test: held {}", dir.display()));
    copy(Level::Debug, "test: a detail");
    let mut started = false;
    let log = open(&dir, &subject, &program, Level::Info, || started = true);
    let mut log = log.expect("open the log");
    assert!(started);
    // A message of another thread has no step.
    let other = std::thread::spawn(|| {
        copy(Level::Warn, "test: beside");
        copy(Level::Debug, "test: a detail beside");
    });
    other.join().expect("the thread ends");
    recent_calls().at_step(5);
    let block = ["", "test: one", "  | more", ""].map(str::to_string);
    copy_block(Level::Info, &block);
    copy_block(Level::Error, &block[..1]);
    copy(Level::Error, "");
    log.write(TextSource::Kernel, b"lv2(2): \x1b\r\npart");
    let name = std::fs::read_to_string(dir.join(LATEST_FILE)).expect("read the pointer");
    let name = name.trim_end();
    let run = dir.join(name);
    let (_, label) = name.split_once("Z-").expect("a label");
    let pid = std::process::id();
    assert_eq!(label, format!("a_title-fw4.93-p{pid}"));
    // The files have the text before the boot ends.
    let read = |name: &str| std::fs::read_to_string(run.join(name)).expect("read a file");
    assert_eq!(read(KERNEL_FILE), "lv2(2): \x1b\r\npart");
    let head: Vec<String> = read(LOG_FILE).lines().take(9).map(str::to_owned).collect();
    assert_eq!(head[0], "CellGov log, format 6");
    assert_eq!(head[3], "duration  not ended       ");
    let sep = std::path::MAIN_SEPARATOR;
    let up = format!("..{sep}..");
    assert_eq!(
        head[6..],
        [
            &format!("title     the kernel {up}{sep}lv2_kernel.self"),
            "firmware  4.93",
            "---"
        ]
    );
    assert_eq!(
        read(TIMELINE_FILE).lines().take(9).collect::<Vec<_>>(),
        head
    );
    recent_calls().at_step(6);
    // No filter drops the record that ends the run.
    copy_end(Level::Debug, "test: outcome");
    // A thread of the open compresses the older of the two. After the close,
    // this run could count as the newest ended one.
    let wait = Instant::now();
    let gzip = [old[0].join("game.tty.gz")];
    while entries(&old[0]) != gzip && wait.elapsed() < LIMIT {
        std::thread::sleep(POLL);
    }
    assert_eq!(entries(&old[0]), gzip);
    assert_eq!(entries(&old[1]), [old[1].join(GAME_FILE)]);
    close(0, false);
    copy(Level::Error, "test: after");

    let first = [
        "           0 WARN  test: held ..",
        "           5 INFO  test: one",
        "             |   | more",
    ];
    let end = "           6 DEBUG test: outcome";
    let ended = "           6 INFO  run: ended, exit 0";
    let own = [&first[..], &[end, ended, "           - WARN  test: beside"]].concat();
    let timeline = [
        &first[..],
        &[
            r"           5 TEXT  kernel: lv2(2): \x1b",
            end,
            "           6 TEXT  kernel: part",
            ended,
        ],
    ]
    .concat();
    for (name, expected) in [(LOG_FILE, own), (TIMELINE_FILE, timeline)] {
        let text = read(name);
        assert_eq!(text.lines().skip(9).collect::<Vec<_>>(), expected, "{name}");
        let duration = text.lines().nth(3).expect("the duration");
        assert!(duration.trim_end().ends_with(" s"), "{duration}");
    }
    let names = [LOG_FILE, GAME_FILE, KERNEL_FILE, TIMELINE_FILE];
    assert_eq!(entries(&run), names.map(|name| run.join(name)));
}

#[test]
fn a_log_has_the_messages_down_to_the_level_that_its_caller_gives() {
    let _one = ONE_LOG.lock().unwrap_or_else(PoisonError::into_inner);
    let levels = [
        Level::Fatal,
        Level::Error,
        Level::Warn,
        Level::Info,
        Level::Debug,
        Level::Trace,
    ];
    for (count, lowest) in levels.into_iter().enumerate() {
        let scratch = scratch_labeled("boot_log_levels");
        hold(show);
        let (subject, program) = (Subject::default(), Program::default());
        let log = open(&scratch, &subject, &program, lowest, || ());
        log.expect("open the log");
        for level in levels {
            copy(level, &format!("test: {level:?}"));
        }
        close(0, false);
        let name = std::fs::read_to_string(scratch.join(LATEST_FILE)).expect("read the pointer");
        for file in [LOG_FILE, TIMELINE_FILE] {
            let text = std::fs::read_to_string(scratch.join(name.trim_end()).join(file));
            let text = text.expect("read the log");
            for (index, level) in levels.iter().enumerate() {
                let has = text.contains(&format!(" test: {level:?}\n"));
                assert_eq!(has, index <= count, "{level:?} at {lowest:?}: {text}");
            }
            assert!(text.contains(" INFO  run: ended, exit 0\n"), "{text}");
        }
    }
}

#[test]
fn a_boot_whose_log_file_the_host_refuses_leaves_no_folder() {
    let scratch = scratch_labeled("boot_log_no_file");
    // One of the files exists, so the host refuses to create it.
    let start = SystemTime::now();
    let folder = RunFolder::create(&scratch, start, "t-fw1.00", 1).expect("create the run");
    std::fs::write(folder.path.join(TIMELINE_FILE), "").expect("write a file");
    let head = Head::new(
        &Folders::of_run(&folder.path),
        start,
        &Program::default(),
        &Subject::default(),
    );
    let refused = create_files(folder, &head, Level::Info).expect_err("the file is there");
    assert_eq!(refused.kind(), std::io::ErrorKind::AlreadyExists);
    assert!(entries(&scratch).is_empty());
}
