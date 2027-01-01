use std::collections::BTreeMap;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use cellgov_testkit::scratch::scratch_labeled;

use super::*;
use crate::folder::{end_file, GAME_FILE, LOG_FILE};

/// A log of `length` bytes, which are not the same in each part of it.
fn text(length: u64) -> Vec<u8> {
    (0..length).map(|at| (at / 256 + at) as u8).collect()
}

fn large() -> Vec<u8> {
    text(PLAIN_BYTES + CHUNK as u64 + 1)
}

fn start(seconds: u64) -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(seconds)
}

/// A run under way that started at `seconds` and has these `logs`.
fn run(log_dir: &Path, seconds: u64, logs: &[(&str, &[u8])]) -> RunFolder {
    let run = RunFolder::create(log_dir, start(seconds), "t-fw1.00", 1).expect("create the run");
    for (name, bytes) in logs {
        std::fs::write(run.path.join(name), bytes).expect("write a log");
    }
    run
}

fn ended(log_dir: &Path, seconds: u64, logs: &[(&str, &[u8])]) -> PathBuf {
    run(log_dir, seconds, logs).path.clone()
}

fn unzipped(path: &Path) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut decoder = GzDecoder::new(File::open(path).expect("open the file"));
    decoder.read_to_end(&mut bytes).expect("decompress it");
    bytes
}

/// The bytes of each file in `run`, by its name. A gzip file has the bytes
/// that it compresses.
fn files(run: &Path) -> BTreeMap<String, Vec<u8>> {
    let entries = std::fs::read_dir(run).expect("read the folder");
    let files = entries.map(|entry| {
        let path = entry.expect("an entry").path();
        let name = path.file_name().expect("a name").to_string_lossy();
        let bytes = if name == "running.lock" {
            // Windows refuses a read of a locked file.
            Vec::new()
        } else if name.ends_with(GZIP) {
            unzipped(&path)
        } else {
            std::fs::read(&path).expect("read a file")
        };
        (name.into_owned(), bytes)
    });
    files.collect()
}

fn owned(files: &[(&str, &[u8])]) -> BTreeMap<String, Vec<u8>> {
    let files = files.iter();
    files
        .map(|(name, bytes)| (name.to_string(), bytes.to_vec()))
        .collect()
}

#[test]
fn only_the_large_logs_of_runs_before_the_newest_ended_one_become_gzip_files() {
    let scratch = scratch_labeled("boot_log_compress");
    let (large, limit) = (large(), text(PLAIN_BYTES));
    let end = end_file(GAME_FILE, 1 << 26);
    let old = ended(
        &scratch,
        2,
        &[
            (GAME_FILE, &large),
            (&end, &large),
            (LOG_FILE, &limit),
            ("notes.txt", &large),
        ],
    );
    let old_gzip = [
        ("game.tty.gz", large.as_slice()),
        ("game.end-000067108864.tty.gz", &large),
        (LOG_FILE, &limit),
        ("notes.txt", &large),
    ];
    let logs = [(GAME_FILE, large.as_slice()), (LOG_FILE, &large)];
    let under_way = run(&scratch, 1, &logs);
    // The logs of an older CellGov.
    let older = ended(
        &scratch,
        0,
        &[
            ("TTY.log", &large),
            ("debug.log", &large),
            ("CellGov.log", b""),
        ],
    );
    let newest_ended = ended(&scratch, 3, &logs);
    let newest = run(&scratch, 4, &logs);
    let plain = files(&under_way.path);

    compress_old_runs(&scratch).expect("compress the old runs");
    assert_eq!(files(&old), owned(&old_gzip));
    let older_gzip = [
        ("TTY.log.gz", large.as_slice()),
        ("debug.log.gz", &large),
        ("CellGov.log", b""),
    ];
    assert_eq!(files(&older), owned(&older_gzip));
    assert_eq!(files(&newest_ended), owned(&logs));
    // Each run under way still has its lock file.
    assert_eq!(plain.len(), 3);
    assert_eq!(files(&under_way.path), plain);
    assert_eq!(files(&newest.path), plain);

    // The next boot finds one more run to compress, and no work in the old one.
    drop((under_way, newest));
    compress_old_runs(&scratch).expect("compress the old runs");
    assert_eq!(files(&old), owned(&old_gzip));
    let gzip = [
        ("game.tty.gz", large.as_slice()),
        ("cellgov.log.gz", &large),
    ];
    assert_eq!(files(&newest_ended), owned(&gzip));
}

#[test]
fn a_run_that_another_boot_holds_stays_and_the_next_boot_compresses_it() {
    let scratch = scratch_labeled("boot_log_claimed");
    let large = large();
    let old = ended(&scratch, 1, &[(GAME_FILE, &large)]);
    let claim = RunFolder::claim(&old).expect("take the lock");
    assert!(claim.is_some());
    assert!(RunFolder::claim(&old).expect("ask for the lock").is_none());
    compress_run(&old).expect("leave the run");
    assert_eq!(files(&old)[GAME_FILE], large);
    drop(claim);
    compress_run(&old).expect("compress the run");
    assert_eq!(files(&old), owned(&[("game.tty.gz", &large)]));
}

#[test]
fn a_compression_that_stopped_half_way_leaves_a_whole_copy_that_the_next_boot_finds() {
    let scratch = scratch_labeled("boot_log_stopped");
    let large = large();
    let gzip = scratch.join("whole.gz");
    let log = scratch.join("whole");
    std::fs::write(&log, &large).expect("write a log");
    write_gzip(&log, &gzip).expect("compress it");
    let whole = std::fs::read(&gzip).expect("read the gzip file");
    let part = &whole[..whole.len() / 2];
    // The files at each point where a kill can stop the work.
    type Files<'a> = &'a [(&'a str, &'a [u8])];
    let rows: [(&str, Files<'_>); 4] = [
        ("in the write", &[("game.tty.p1.gz.part", part)]),
        ("before the rename", &[("game.tty.p1.gz.part", &whole)]),
        ("after the rename", &[("game.tty.gz", &whole)]),
        (
            "in the write of the next boot",
            &[("game.tty.gz", &whole), ("game.tty.p1.gz.part", part)],
        ),
    ];
    for (index, (row, left)) in rows.into_iter().enumerate() {
        let run = ended(&scratch, index as u64 + 1, &[(GAME_FILE, &large)]);
        for (name, bytes) in left {
            std::fs::write(run.join(name), bytes).expect("write a file");
        }
        // The killed boot leaves the lock file too.
        std::fs::write(run.join("running.lock"), "").expect("write the lock file");
        compress_run(&run).expect("compress the run");
        assert_eq!(files(&run), owned(&[("game.tty.gz", &large)]), "{row}");
    }
}

#[test]
fn two_boots_that_compress_one_log_at_the_same_time_leave_a_whole_gzip_file() {
    let scratch = scratch_labeled("boot_log_two_at_once");
    let large = large();
    let log = scratch.join(GAME_FILE);
    std::fs::write(&log, &large).expect("write a log");
    // The other boot opens its file first, and writes to it last.
    let other = with_end(&log, &gzip_part_end(std::process::id() + 1));
    let other = File::create(other).expect("create the file of the other boot");
    compress(&log, |from, part| {
        // This boot writes to the file of its own process.
        assert_eq!(part, with_end(from, &gzip_part_end(std::process::id())));
        write_gzip(from, part)
    })
    .expect("compress the log");
    other.set_len(1).expect("write to that file");
    drop(other);
    assert!(!log.exists());
    assert_eq!(unzipped(&scratch.join("game.tty.gz")), large);
}

#[test]
fn a_run_whose_end_the_host_does_not_tell_stays_and_the_other_ones_are_compressed() {
    let scratch = scratch_labeled("boot_log_unknown_end");
    let large = large();
    let logs = [(GAME_FILE, large.as_slice())];
    let runs = [1, 2, 3].map(|seconds| ended(&scratch, seconds, &logs));
    // A link to itself on Unix, and a folder on Windows: neither opens.
    let lock = runs[0].join("running.lock");
    #[cfg(unix)]
    std::os::unix::fs::symlink("running.lock", &lock).expect("create a link");
    #[cfg(not(unix))]
    std::fs::create_dir(&lock).expect("create a folder");

    assert!(compress_old_runs(&scratch).is_err());
    assert!(runs[0].join(GAME_FILE).exists());
    assert_eq!(files(&runs[1]), owned(&[("game.tty.gz", &large)]));
    assert_eq!(files(&runs[2]), owned(&logs));
}

#[test]
fn a_log_whose_gzip_file_the_host_refuses_stays_and_the_other_ones_are_compressed() {
    let scratch = scratch_labeled("boot_log_no_gzip");
    let large = large();
    let logs = [(GAME_FILE, large.as_slice()), (LOG_FILE, &large)];
    let refused = ended(&scratch, 1, &logs);
    // No file replaces a folder.
    std::fs::create_dir(refused.join("cellgov.log.gz")).expect("create a folder");
    let other = ended(&scratch, 2, &logs);
    ended(&scratch, 3, &logs);
    assert!(compress_old_runs(&scratch).is_err());
    std::fs::remove_dir(refused.join("cellgov.log.gz")).expect("remove the folder");
    let kept = [("game.tty.gz", large.as_slice()), (LOG_FILE, &large)];
    assert_eq!(files(&refused), owned(&kept));
    let gzip = [
        ("game.tty.gz", large.as_slice()),
        ("cellgov.log.gz", &large),
    ];
    assert_eq!(files(&other), owned(&gzip));
}

#[test]
fn a_log_that_is_gone_hides_no_refusal_of_a_later_log() {
    let scratch = scratch_labeled("boot_log_gone");
    let large = large();
    let logs = ["gone.log", "refused.log", "last.log"].map(|name| scratch.join(name));
    for log in &logs[1..] {
        std::fs::write(log, &large).expect("write a log");
    }
    std::fs::create_dir(scratch.join("refused.log.gz")).expect("create a folder");
    let refused = compress_each(&logs).expect_err("the host refuses one");
    assert_ne!(refused.kind(), io::ErrorKind::NotFound);
    assert!(logs[1].exists());
    assert_eq!(unzipped(&scratch.join("last.log.gz")), large);
    assert!(compress_each(&logs[..1]).is_ok());
}

#[test]
fn a_gzip_file_that_differs_from_its_log_leaves_only_the_log() {
    let scratch = scratch_labeled("boot_log_differs");
    let large = large();
    let run = ended(&scratch, 1, &[(GAME_FILE, &large)]);
    let other = scratch.join("other");
    std::fs::write(&other, &large[1..]).expect("write a file");
    let refused = compress(&run.join(GAME_FILE), |_, gzip| write_gzip(&other, gzip));
    let refused = refused.expect_err("the check refuses the file");
    assert_eq!(refused.kind(), io::ErrorKind::InvalidData);
    assert_eq!(files(&run), owned(&[(GAME_FILE, &large)]));
}

#[test]
fn a_gzip_file_passes_the_check_only_with_each_byte_of_the_log() {
    let scratch = scratch_labeled("boot_log_check");
    let (log, other, gzip) = (
        scratch.join("log"),
        scratch.join("other"),
        scratch.join("log.gz"),
    );
    let large = large();
    std::fs::write(&log, &large).expect("write a log");
    let mut changed = large.clone();
    *changed.last_mut().expect("a byte") ^= 1;
    let mut longer = large.clone();
    longer.push(0);
    let shorter = large[..large.len() - 1].to_vec();
    for (row, bytes, passes) in [
        ("the same", &large, true),
        ("a changed byte", &changed, false),
        ("one more byte", &longer, false),
        ("one byte less", &shorter, false),
    ] {
        std::fs::write(&other, bytes).expect("write a file");
        write_gzip(&other, &gzip).expect("compress it");
        assert_eq!(check(&log, &gzip).is_ok(), passes, "{row}");
    }
    write_gzip(&log, &gzip).expect("compress it");
    let whole = std::fs::read(&gzip).expect("read the gzip file");
    std::fs::write(&gzip, &whole[..whole.len() - 1]).expect("cut the gzip file");
    assert!(check(&log, &gzip).is_err());
}
