//! The log of a boot from a synthetic store, whose executable fails ELF
//! parsing after the boot starts its log.

use std::path::{Path, PathBuf};

use super::boot_firmware_floor_warning::{Store, FIRMWARE, TITLE_ID};

/// A store whose executable has the ELF magic and nothing else, so that the
/// boot starts and then refuses it.
fn store(label: &str) -> Store {
    let store = Store::new(label, None);
    let eboot = store.root.join("dev_hdd0/game/TEST00000/USRDIR/EBOOT.BIN");
    std::fs::write(eboot, b"\x7fELF").expect("write the executable");
    store
}

/// The entries of `dir`, sorted.
fn entries(dir: &Path) -> Vec<PathBuf> {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("read {}: {e}", dir.display()))
        .map(|entry| entry.expect("an entry").path())
        .collect();
    entries.sort();
    entries
}

#[test]
fn a_boot_logs_its_lines_beside_the_vfs_root_and_the_next_boot_keeps_them() {
    let store = store("boot_log_runs");
    let log = store.root.join("log");

    let (code, stdout, stderr) = store.boot_with(&["--no-log"]);
    assert!(!log.exists(), "--no-log writes no log");

    let logged = store.boot_with(&[]);
    assert_eq!(logged, (code, stdout.clone(), stderr.clone()));
    let first = entries(&log).pop().expect("the run of the first boot");
    let files = [first.join("CellGov.log"), first.join("TTY.log")];
    assert_eq!(entries(&first), files);
    let report = std::fs::read_to_string(&files[0]).expect("read the report");
    let command = report.lines().nth(2).expect("a command line");
    assert!(command.contains(" boot run --title-manifest "), "{report}");
    for line in stderr.lines().chain(stdout.lines()) {
        assert!(
            report.lines().any(|l| l == line),
            "no line {line:?}:\n{report}"
        );
    }
    assert!(
        report.contains(TITLE_ID) && report.contains(FIRMWARE),
        "{report}"
    );

    // A muted boot logs too.
    let (quiet_code, _, _) = store.boot_with(&["--quiet"]);
    assert_eq!(quiet_code, code);
    let runs = entries(&log);
    assert_eq!(runs.len(), 2, "{runs:?}");
    assert_eq!(runs[0], first);
    let kept = std::fs::read_to_string(&files[0]).expect("read the first report again");
    assert_eq!(kept, report);
}

#[test]
fn a_log_folder_that_the_host_refuses_gives_a_warning_and_the_same_outcome() {
    let store = store("boot_log_refused_folder");
    let (code, stdout, stderr) = store.boot_with(&["--no-log"]);
    std::fs::write(store.root.join("log"), "a file").expect("write a file");
    let (refused_code, refused_stdout, refused_stderr) = store.boot_with(&[]);
    assert_eq!((refused_code, refused_stdout), (code, stdout));
    let (warnings, rest): (Vec<&str>, Vec<&str>) = refused_stderr
        .lines()
        .partition(|line| line.starts_with("boot log: "));
    assert_eq!(warnings.len(), 1, "{refused_stderr}");
    assert_eq!(rest, stderr.lines().collect::<Vec<_>>());
}
