use cellgov_testkit::scratch::scratch_labeled;

use super::*;

fn at(seconds: u64) -> SystemTime {
    UNIX_EPOCH + Duration::from_millis(seconds * 1000 + 7)
}

fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .expect("read the folder")
        .map(|entry| entry.expect("an entry").file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

const LABEL: &str = "TEST00000-fw1.00";

/// The files of [`ended_run`], sorted.
const LOGS: [&str; 5] = [LOG_FILE, GAME_FILE, KERNEL_FILE, MEMORY_FILE, TIMELINE_FILE];

/// The first file of each log that a boot writes, and of each log that an older
/// CellGov wrote. On Windows, two of the names are equal.
fn new_and_old_files() -> (&'static [&'static str], &'static [&'static str]) {
    FIRST_FILES.split_at(5)
}

fn write_logs(run: &Path, names: &[&str]) {
    for name in names {
        std::fs::write(run.join(name), name).expect("write a log");
    }
}

/// An ended run that started at `seconds` and has each log.
fn ended_run(log_dir: &Path, seconds: u64) -> PathBuf {
    let run = RunFolder::create(log_dir, at(seconds), LABEL, 1).expect("create the run");
    write_logs(&run.path, new_and_old_files().0);
    run.path.clone()
}

/// An ended run of an older CellGov, with its form of name and its files.
fn older_run(log_dir: &Path, seconds: u64) -> PathBuf {
    let start = utc_text(at(seconds)).replace(['-', ':'], "");
    let name = start.replace(['T', '.'], "-").replace('Z', "-p1");
    let path = log_dir.join(name);
    std::fs::create_dir_all(&path).expect("create the run");
    write_logs(&path, new_and_old_files().1);
    path
}

#[test]
fn a_run_name_gives_the_utc_start_the_label_and_the_process() {
    // The Gregorian calendar: 2000 and 2024 are leap years, and 2100 is not.
    for (seconds, start, text) in [
        (0, "19700101T000000.007Z", "1970-01-01T00:00:00.007Z"),
        (
            951_782_400,
            "20000229T000000.007Z",
            "2000-02-29T00:00:00.007Z",
        ),
        (
            1_735_689_599,
            "20241231T235959.007Z",
            "2024-12-31T23:59:59.007Z",
        ),
        (
            1_798_200_386,
            "20261225T120626.007Z",
            "2026-12-25T12:06:26.007Z",
        ),
        (
            4_107_542_400,
            "21000301T000000.007Z",
            "2100-03-01T00:00:00.007Z",
        ),
    ] {
        let name = run_name(at(seconds), LABEL, 9);
        assert_eq!(name, format!("{start}-TEST00000-fw1.00-p9"));
        assert_eq!(utc_text(at(seconds)), text);
        assert_eq!(run_start(&name), Some(time_digits(text)));
    }
    let older = run_start("20261225-120626-007-p9");
    assert_eq!(older.as_deref(), Some("20261225120626007"));
}

#[test]
fn a_run_label_has_only_portable_characters_and_at_most_forty_of_them() {
    let long = "a".repeat(50);
    let rows = [
        ("../a/b\\c: d", "1.00", ".._a_b_c_d-fw1.00".to_string()),
        ("CON", "1.00", "CON-fw1.00".to_string()),
        ("My Game", "1.00", "My_Game-fw1.00".to_string()),
        ("Pok\u{e9}mon", "1.00", "Pok_mon-fw1.00".to_string()),
        ("TEST00000", "../4.93", "TEST00000-fw.._4.93".to_string()),
        ("TEST00000", "4.93", "TEST00000-fw4.93".to_string()),
        ("TEST00000", "none", "TEST00000-fwnone".to_string()),
        (&long, "4.93", format!("{}-fw4.93", "a".repeat(33))),
        (&long, &long, format!("{}-fw{}", &long[..20], &long[..17])),
        ("beside-p9", "unknown", "beside-p9-fwunknown".to_string()),
        ("lv2-kernel", "4.93", "lv2-kernel-fw4.93".to_string()),
        ("\u{30bc}\u{30eb}\u{30c0}", "1.00", "_-fw1.00".to_string()),
    ];
    for (id, firmware, label) in rows {
        assert_eq!(run_label(id, firmware), label);
        // The start comes first, so no name is one that Windows reserves.
        let name = run_name(at(0), &label, 9);
        assert!(name.starts_with("19700101T"), "{name}");
        assert!(run_start(&name).is_some(), "{name}");
    }
}

#[test]
fn only_the_form_of_a_run_name_counts_as_a_run() {
    let long = format!("20261225T120626.007Z-{}-p9", "a".repeat(41));
    for name in [
        "",
        "2026-12-25-p9",
        "20261225",
        "20261225-120626-007",
        "20261225-120626-007-9",
        "20261225-120626-007-a-p9",
        "20261225-120626-007-p",
        "20261225-120626-007-p9-copy",
        "20261225-120626-007-p9x",
        "20261225-120626-00x-p9",
        "20261225-12062x-007-p9",
        "20261225T120626.007-a-p9",
        "20261225T120626.007Z",
        "20261225T120626.007Z--p9",
        "20261225T120626.007Z-a",
        "20261225T120626.007Z-a b-p9",
        "20261225T120626.007Z-a-p",
        "20261225T120626.007Z-a-p9 - Copy",
        "20261225T120626.007Z-a-p9x",
        &long,
        "20261225T120626.007Z-p9",
        "20261225T120626.00xZ-a-p9",
        "2026122x-120626-007-p9",
        "notes",
    ] {
        assert_eq!(run_start(name), None, "{name}");
    }
}

#[test]
fn a_new_run_leaves_the_kept_runs_and_removes_only_what_a_boot_wrote() {
    let scratch = scratch_labeled("boot_log_removal");
    let dir = scratch.join("log");
    // On one day, each name of an older CellGov sorts before the names of today.
    let runs: Vec<PathBuf> = (1..=13)
        .map(|second| match second % 2 {
            0 => older_run(&dir, second),
            _ => ended_run(&dir, second),
        })
        .collect();
    for name in [
        end_file(GAME_FILE, 9),
        end_file(GAME_FILE, 1 << 40) + ".gz",
        end_file(LOG_FILE, 9) + &gzip_part_end(9),
        "TTY.end-000000000009.log".to_string(),
        "latest.txt.part".to_string(),
    ] {
        std::fs::write(runs[0].join(name), "of a boot").expect("write a file");
    }
    // Every third run has only compressed logs.
    for (index, run) in runs.iter().enumerate().skip(2).step_by(3) {
        let (new, old) = new_and_old_files();
        for name in if index % 2 == 0 { new } else { old } {
            let gzip = run.join(format!("{name}.gz"));
            std::fs::rename(run.join(name), gzip).expect("rename a log");
        }
    }
    // Files of the user. No boot gives these names to a file of a run.
    let own = [
        "TTY.end-+00000000009.log",
        "TTY.end-9.log",
        "TTY.log.gz.gz",
        "TTY.log.gz.part",
        "TTY.log.p.gz.part",
        "TTY.log.p9x.gz.part",
        "game.end-000000000009.log",
        "latest.txt",
        "mine.end-000000000009.log",
        "mine.gz",
        "notes.txt",
    ];
    for name in own {
        std::fs::write(runs[1].join(name), "mine").expect("write a file");
    }
    // Folders that are no runs. The last one has no label.
    let others = ["0-notes", "notes", "19700101T000000.007Z-p1"];
    for other in others {
        std::fs::create_dir(dir.join(other)).expect("create a folder");
        std::fs::write(dir.join(other).join(GAME_FILE), "").expect("write a file");
    }
    std::fs::write(dir.join("0.txt"), "mine").expect("write a file");

    remove_old_runs(&dir, RUNS_KEPT, at(14)).expect("remove the old runs");
    let name = |run: &PathBuf| run.file_name().unwrap().to_str().unwrap().to_string();
    let mut kept: Vec<String> = runs[3..].iter().map(name).collect();
    kept.extend([name(&runs[1]), "0.txt".to_string()]);
    kept.extend(others.map(str::to_string));
    kept.sort();
    assert_eq!(names(&dir), kept);
    assert_eq!(names(&runs[1]), own);
    assert_eq!(names(&runs[3]), ["CellGov.log", "TTY.log", "debug.log"]);
    assert_eq!(
        names(&runs[5]),
        ["CellGov.log.gz", "TTY.log.gz", "debug.log.gz"]
    );
    assert_eq!(names(&runs[4]), LOGS);
}

#[test]
fn the_pointer_names_the_run_that_started_last_whichever_boot_writes_it() {
    let scratch = scratch_labeled("boot_log_latest");
    let start = |seconds| {
        let run = RunFolder::create(&scratch, at(seconds), LABEL, 1).expect("create the run");
        std::fs::write(run.path.join(GAME_FILE), "").expect("write a log");
        run
    };
    let pointer = scratch.join(LATEST_FILE);
    let named = || std::fs::read_to_string(&pointer).expect("read the pointer");
    let name = |second| format!("{}\n", run_name(at(second), LABEL, 1));
    let (first, second) = (start(1), start(2));
    point_to_newest(&scratch, &second.path).expect("write the pointer");
    assert_eq!(named(), name(2));
    // The first boot comes to its pointer after the second one.
    point_to_newest(&scratch, &first.path).expect("write the pointer");
    assert_eq!(named(), name(2));
    // A folder with no log can belong to a boot that then gets none.
    let starting = RunFolder::create(&scratch, at(4), LABEL, 1).expect("create the run");
    let third = start(3);
    point_to_newest(&scratch, &third.path).expect("write the pointer");
    assert_eq!(named(), name(3));
    assert_eq!(names(&third.path), [GAME_FILE, LOCK_FILE]);
    drop(starting);

    std::fs::remove_file(&pointer).expect("remove the pointer");
    std::fs::create_dir(&pointer).expect("create a folder");
    assert!(point_to_newest(&scratch, &third.path).is_err());
    assert_eq!(names(&third.path), [GAME_FILE, LOCK_FILE]);
}

#[test]
fn a_run_that_still_writes_stays_until_it_ends_and_a_killed_one_counts_as_ended() {
    let scratch = scratch_labeled("boot_log_running");
    let running = RunFolder::create(&scratch, at(1), LABEL, 1).expect("create the run");
    std::fs::write(running.path.join(GAME_FILE), "").expect("write a log");
    let killed = ended_run(&scratch, 2);
    // A killed boot leaves its lock file, and the host drops the lock.
    std::fs::write(killed.join(LOCK_FILE), "").expect("write the lock file");
    // A boot that starts has a folder before it has a lock.
    let starting = scratch.join(run_name(at(3), LABEL, 1));
    std::fs::create_dir(&starting).expect("create a folder");

    remove_old_runs(&scratch, 0, at(4)).expect("remove the old runs");
    assert_eq!(names(&running.path), [GAME_FILE, LOCK_FILE]);
    assert!(!killed.exists());
    assert!(starting.exists());

    let path = running.path.clone();
    drop(running);
    assert_eq!(names(&path), [GAME_FILE]);
    remove_old_runs(&scratch, 0, at(4)).expect("remove the old runs");
    assert!(!path.exists());
}

#[test]
fn a_folder_with_no_log_goes_a_day_after_its_start_unless_a_boot_holds_its_lock() {
    const DAY: u64 = 86_400;
    let scratch = scratch_labeled("boot_log_killed_at_start");
    let held = RunFolder::create(&scratch, at(1), LABEL, 1).expect("create the run");
    // A boot killed before its lock file, and one killed after it.
    let bare = scratch.join(run_name(at(2), LABEL, 1));
    std::fs::create_dir(&bare).expect("create a folder");
    let unlocked = scratch.join(run_name(at(2), LABEL, 2));
    std::fs::create_dir(&unlocked).expect("create a folder");
    std::fs::write(unlocked.join(LOCK_FILE), "").expect("write the lock file");
    let young = scratch.join(run_name(at(3), LABEL, 1));
    std::fs::create_dir(&young).expect("create a folder");

    // At the limit itself, both killed boots still count as boots that start.
    remove_old_runs(&scratch, 0, at(DAY + 2)).expect("remove the old runs");
    assert_eq!(names(&scratch).len(), 4);

    remove_old_runs(&scratch, 0, at(DAY + 3)).expect("remove the old runs");
    assert!(!bare.exists());
    assert!(!unlocked.exists());
    assert!(young.exists());
    assert_eq!(names(&held.path), [LOCK_FILE]);
}

#[test]
fn a_run_whose_lock_the_host_does_not_open_stays_and_the_next_one_goes() {
    let scratch = scratch_labeled("boot_log_unread_lock");
    let unread = ended_run(&scratch, 1);
    let ended = ended_run(&scratch, 2);
    // A link to itself on Unix, and a folder on Windows: neither opens.
    let lock = unread.join(LOCK_FILE);
    #[cfg(unix)]
    std::os::unix::fs::symlink(LOCK_FILE, &lock).expect("create a link");
    #[cfg(not(unix))]
    std::fs::create_dir(&lock).expect("create a folder");

    assert!(has_ended(&unread, true).is_err());
    assert!(remove_old_runs(&scratch, 0, at(3)).is_err());
    let left = [
        LOG_FILE,
        GAME_FILE,
        KERNEL_FILE,
        MEMORY_FILE,
        LOCK_FILE,
        TIMELINE_FILE,
    ];
    assert_eq!(names(&unread), left);
    assert!(!ended.exists());
}

#[test]
fn two_runs_that_start_together_get_two_folders() {
    let scratch = scratch_labeled("boot_log_together");
    let first = RunFolder::create(&scratch, at(1), LABEL, 1).expect("create the first");
    let second = RunFolder::create(&scratch, at(1), LABEL, 2).expect("create the second");
    assert_ne!(first.path, second.path);
}
