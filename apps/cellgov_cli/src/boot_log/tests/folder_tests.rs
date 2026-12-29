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

/// An ended run that started at `seconds` and has both files.
fn ended_run(log_dir: &Path, seconds: u64) -> PathBuf {
    let run = RunFolder::create(log_dir, at(seconds), 1).expect("create the run");
    for name in [TTY_FILE, REPORT_FILE] {
        std::fs::write(run.path.join(name), name).expect("write a log");
    }
    run.path.clone()
}

#[test]
fn a_run_name_gives_the_utc_start_and_the_process() {
    // The Gregorian calendar: 2000 and 2024 are leap years, and 2100 is not.
    for (seconds, name, text) in [
        (0, "19700101-000000-007-p9", "1970-01-01T00:00:00.007Z"),
        (
            951_782_400,
            "20000229-000000-007-p9",
            "2000-02-29T00:00:00.007Z",
        ),
        (
            1_735_689_599,
            "20241231-235959-007-p9",
            "2024-12-31T23:59:59.007Z",
        ),
        (
            1_798_200_386,
            "20261225-120626-007-p9",
            "2026-12-25T12:06:26.007Z",
        ),
        (
            4_107_542_400,
            "21000301-000000-007-p9",
            "2100-03-01T00:00:00.007Z",
        ),
    ] {
        assert_eq!(run_name(at(seconds), 9), name);
        assert!(is_run_name(name), "{name}");
        assert_eq!(utc_text(at(seconds)), text);
    }
}

#[test]
fn only_the_form_of_a_run_name_counts_as_a_run() {
    for name in [
        "",
        "2026-12-25-p9",
        "20261225",
        "20261225-120626-007",
        "20261225-120626-007-9",
        "20261225-120626-007-p",
        "20261225-120626-007-p9-copy",
        "20261225-120626-007-p9x",
        "20261225-120626-00x-p9",
        "20261225-12062x-007-p9",
        "2026122x-120626-007-p9",
        "notes",
    ] {
        assert!(!is_run_name(name), "{name}");
    }
}

#[test]
fn a_new_run_leaves_the_kept_runs_and_removes_only_what_a_boot_wrote() {
    let scratch = scratch_labeled("boot_log_removal");
    let dir = scratch.join("log");
    let runs: Vec<PathBuf> = (1..=5).map(|second| ended_run(&dir, second)).collect();
    std::fs::write(runs[1].join("notes.txt"), "mine").expect("write a file");
    // Folders that are no runs, one before the run names and one after them.
    std::fs::create_dir(dir.join("0-notes")).expect("create a folder");
    std::fs::create_dir(dir.join("notes")).expect("create a folder");
    std::fs::write(dir.join("0.txt"), "mine").expect("write a file");

    remove_old_runs(&dir, 2, at(6)).expect("remove the old runs");
    let name = |run: &PathBuf| run.file_name().unwrap().to_str().unwrap().to_string();
    assert_eq!(
        names(&dir),
        [
            "0-notes",
            "0.txt",
            &name(&runs[1]),
            &name(&runs[3]),
            &name(&runs[4]),
            "notes"
        ]
    );
    assert_eq!(names(&runs[1]), ["notes.txt"]);
    assert_eq!(names(&runs[3]), [REPORT_FILE, TTY_FILE]);
}

#[test]
fn a_run_that_still_writes_stays_until_it_ends_and_a_killed_one_counts_as_ended() {
    let scratch = scratch_labeled("boot_log_running");
    let running = RunFolder::create(&scratch, at(1), 1).expect("create the run");
    std::fs::write(running.path.join(TTY_FILE), "").expect("write a log");
    let killed = ended_run(&scratch, 2);
    // A killed boot leaves its lock file, and the host drops the lock.
    std::fs::write(killed.join(LOCK_FILE), "").expect("write the lock file");
    // A boot that starts has a folder before it has a lock.
    let starting = scratch.join(run_name(at(3), 1));
    std::fs::create_dir(&starting).expect("create a folder");

    remove_old_runs(&scratch, 0, at(4)).expect("remove the old runs");
    assert_eq!(names(&running.path), [TTY_FILE, LOCK_FILE]);
    assert!(!killed.exists());
    assert!(starting.exists());

    let path = running.path.clone();
    drop(running);
    assert_eq!(names(&path), [TTY_FILE]);
    remove_old_runs(&scratch, 0, at(4)).expect("remove the old runs");
    assert!(!path.exists());
}

#[test]
fn a_folder_with_no_log_goes_a_day_after_its_start_unless_a_boot_holds_its_lock() {
    const DAY: u64 = 86_400;
    let scratch = scratch_labeled("boot_log_killed_at_start");
    let held = RunFolder::create(&scratch, at(1), 1).expect("create the run");
    // A boot killed before its lock file, and one killed after it.
    let bare = scratch.join(run_name(at(2), 1));
    std::fs::create_dir(&bare).expect("create a folder");
    let unlocked = scratch.join(run_name(at(2), 2));
    std::fs::create_dir(&unlocked).expect("create a folder");
    std::fs::write(unlocked.join(LOCK_FILE), "").expect("write the lock file");
    let young = scratch.join(run_name(at(3), 1));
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
    assert_eq!(names(&unread), [REPORT_FILE, TTY_FILE, LOCK_FILE]);
    assert!(!ended.exists());
}

#[test]
fn two_runs_that_start_together_get_two_folders() {
    let scratch = scratch_labeled("boot_log_together");
    let first = RunFolder::create(&scratch, at(1), 1).expect("create the first");
    let second = RunFolder::create(&scratch, at(1), 2).expect("create the second");
    assert_ne!(first.path, second.path);
}
