use std::path::PathBuf;

use cellgov_testkit::scratch::scratch_labeled;

use super::*;
use crate::cli::parse::{try_parse, BootCommand, Command, DevCommand};
use crate::guest_output::GuestOutput;

/// The run folders of `log_dir`, oldest first.
fn runs(log_dir: &Path) -> Vec<PathBuf> {
    let mut runs: Vec<PathBuf> = std::fs::read_dir(log_dir)
        .expect("read the log folder")
        .map(|entry| entry.expect("an entry").path())
        .collect();
    runs.sort();
    runs
}

#[test]
fn a_log_holds_the_guests_bytes_and_each_line_from_the_hold_to_the_close() {
    // Only this test opens the log of the process. Other tests of the process
    // can print while it is open, so each line of this one has a mark.
    let own = |report: &str| -> Vec<String> {
        let lines = report.lines().filter(|line| line.starts_with("log test: "));
        lines.map(str::to_string).collect()
    };
    let scratch = scratch_labeled("boot_log_lines");
    let dir = scratch.join("log");

    // A command with no log.
    err_line("log test: before");
    assert!(open(&dir, &scratch, &[]).is_none());
    assert!(!dir.exists());

    // A folder that the host refuses: the boot goes on without a log.
    let file = scratch.join("file");
    std::fs::write(&file, "").expect("write a file");
    hold();
    assert!(open(&file, &scratch, &[]).is_none());
    out_line("log test: no log takes this");
    close();

    hold();
    eprintln!("log test: held {}", dir.display());
    let header = [format!("firmware: 4.93 {}", dir.display())];
    let tty = open(&dir, &scratch, &header).expect("open the log");
    let guest = GuestOutput::muted().with_log(Some(tty));
    println!("log test: outcome {}", dir.display());
    guest.write(GuestStream::LogicalConsole, b"lv2(2): \x1b\r\n");
    guest.write(GuestStream::LogicalConsole, b"part");
    let run = runs(&dir).pop().expect("a run folder");
    // Both files have the text before the boot ends.
    assert_eq!(
        std::fs::read(run.join(TTY_FILE)).unwrap(),
        b"lv2(2): \x1b\r\npart"
    );
    let report = std::fs::read_to_string(run.join(REPORT_FILE)).unwrap();
    let lines: Vec<&str> = report.lines().collect();
    assert!(lines[0].starts_with("CellGov "), "{report}");
    assert!(lines[1].starts_with("started "), "{report}");
    assert!(lines[2].starts_with("command: cellgov"), "{report}");
    assert_eq!(lines[3], "firmware: 4.93 <vfs>/log");
    let printed = ["log test: held <vfs>/log", "log test: outcome <vfs>/log"];
    assert_eq!(own(&report), printed);
    close();
    err_line("log test: after");
    let after = std::fs::read_to_string(run.join(REPORT_FILE)).unwrap();
    assert_eq!(own(&after), printed);
    let files = runs(&run);
    assert_eq!(files, [run.join(REPORT_FILE), run.join(TTY_FILE)]);
}

#[test]
fn a_boot_whose_log_file_the_host_refuses_leaves_no_folder() {
    let scratch = scratch_labeled("boot_log_no_file");
    let now = SystemTime::now();
    // The second file exists, so the host refuses to create it.
    let folder = RunFolder::create(&scratch, now, 1).expect("create the run");
    std::fs::write(folder.path.join(REPORT_FILE), "").expect("write a file");
    let mask = Mask::of_process(&scratch);
    let refused = fill(folder, mask, &[], &[], now).expect_err("the report file is there");
    assert_eq!(refused.kind(), std::io::ErrorKind::AlreadyExists);
    assert!(runs(&scratch).is_empty());
}

/// Whether `argv` turns the log off, and its log folder for `vfs_root`.
fn parsed(argv: &[&str], vfs_root: &Path) -> Result<(bool, PathBuf), clap::error::ErrorKind> {
    let argv: Vec<String> = argv.iter().map(|arg| arg.to_string()).collect();
    let log = match try_parse(&argv).map_err(|e| e.kind())?.command {
        Command::Boot(BootCommand::Run(args)) => args.log,
        Command::Dev(DevCommand::RepositoryCensus(args)) => args.log,
        _ => panic!("{argv:?} parsed as another command"),
    };
    Ok((log.no_log, log.directory(vfs_root)))
}

#[test]
fn both_boots_log_beside_the_vfs_root_unless_a_flag_moves_the_log_or_turns_it_off() {
    let boots: [&[&str]; 2] = [
        &["cellgov", "boot", "run", "--title", "t"],
        &[
            "cellgov",
            "dev",
            "repository-census",
            "kernel.elf",
            "--fw",
            "4.93",
            "--pup-sha256",
            "0",
        ],
    ];
    let root = Path::new("store").join("dev_hdd0");
    for boot in boots {
        let with = |extra: &[&str]| parsed(&[boot, extra].concat(), &root);
        let beside = Path::new("store").join("log");
        assert_eq!(with(&["--quiet"]), Ok((false, beside.clone())));
        let moved = with(&["--log-dir", "elsewhere"]);
        assert_eq!(moved, Ok((false, PathBuf::from("elsewhere"))));
        assert_eq!(with(&["--no-log"]), Ok((true, beside)));
        assert_eq!(
            with(&["--no-log", "--log-dir", "elsewhere"]).unwrap_err(),
            clap::error::ErrorKind::ArgumentConflict
        );
    }
}
