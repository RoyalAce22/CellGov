use cellgov_log::{DEBUG_FILE, LATEST_FILE, REPORT_FILE, TTY_FILE};
use cellgov_testkit::scratch::scratch_labeled;

use super::super::{close, err_block, err_line, out_block, warn_line};
use super::*;
use crate::cli::parse::{try_parse, BootCommand, Command, DevCommand};
use crate::guest_output::GuestOutput;

/// A receiver that warns about each text that it gets.
struct Refuses;

impl GuestReceiver for Refuses {
    fn write(&mut self, _stream: GuestStream, _bytes: &[u8]) {
        warn_line("log test: refused");
    }

    fn finish(&mut self) -> Result<(), GuestOutputError> {
        Ok(())
    }
}

#[test]
fn each_way_to_print_a_message_copies_it_to_the_log_beside_the_guests_text() {
    // Only this test opens the log of the process. Other tests of the process
    // can print while it is open, so each line of this one has a mark.
    const TIME: usize = "    0.000000 ".len();
    let scratch = scratch_labeled("boot_log_process");
    let dir = scratch.join("log");
    hold();
    warn_line("log test: held");
    let tty = open(&dir, &scratch, &Subject::default()).expect("open the log");
    let guest = GuestOutput::to(vec![Box::new(Refuses)]).with_log(Some(tty));
    println!("log test: outcome {}", dir.display());
    eprintln!("log test: more");
    let block = ["", "log test: one", "  | log test", ""].map(str::to_string);
    out_block(Level::Debug, &block);
    err_block(Level::Error, &block[..2]);
    err_line(Level::Error, "");
    let sink = crate::game::console_sink(std::rc::Rc::new(GuestOutput::muted()));
    for level in [
        Level::Fatal,
        Level::Error,
        Level::Warn,
        Level::Info,
        Level::Debug,
        Level::Trace,
    ] {
        let at = cellgov_diag::Place::START;
        let level_name = format!("{level:?}");
        let event = cellgov_diag::event!("test", "log test: at {level_name}", level_name);
        let record = cellgov_diag::Record { level, at, event };
        sink.record(cellgov_boot::Stream::Notes, &record);
    }
    guest.write(GuestStream::LogicalConsole, b"lv2(2): \x1b\r\n");
    close(0, false);
    err_line(Level::Error, "log test: after");

    let name = std::fs::read_to_string(dir.join(LATEST_FILE)).expect("read the pointer");
    let run = dir.join(name.trim_end());
    assert_eq!(
        std::fs::read(run.join(TTY_FILE)).unwrap(),
        b"lv2(2): \x1b\r\n"
    );
    let own = |file: &str| -> Vec<String> {
        let log = std::fs::read_to_string(run.join(file)).expect("read a log");
        let texts = log.lines().filter_map(|line| line.get(TIME..));
        let own = texts.filter(|text| text.contains("log test") || text.contains("guest: "));
        own.map(str::to_string).collect()
    };
    let mut printed = vec![
        "WARN  log test: held",
        "INFO  log test: outcome <vfs>/log",
        "INFO  log test: more",
        "DEBUG log test: one",
        "|   | log test",
        "ERROR log test: one",
        "FATAL log test: at Fatal",
        "ERROR log test: at Error",
        "WARN  log test: at Warn",
        "INFO  log test: at Info",
        "DEBUG log test: at Debug",
        "TRACE log test: at Trace",
        "DEBUG guest: 11 bytes at 0 of TTY.log",
        "WARN  log test: refused",
    ];
    assert_eq!(own(DEBUG_FILE), printed);
    let only_debug = |line: &&str| ["DEBUG", "TRACE", "|"].iter().any(|s| line.starts_with(s));
    printed.retain(|line| !only_debug(line));
    assert_eq!(own(REPORT_FILE), printed);
    let head = std::fs::read_to_string(run.join(REPORT_FILE)).unwrap();
    let version = format!("version   {}, commit ", env!("CARGO_PKG_VERSION"));
    assert!(head.lines().nth(1).unwrap().starts_with(&version), "{head}");
}

#[test]
fn a_command_line_gives_each_spelling_of_its_console_identities() {
    const GIVEN: &str = "132,0x8,02:00:00:00:00:AB";
    const PRINTED: &str = "0x84,0x8,02:00:00:00:00:ab";
    let joined = format!("--console-identity={GIVEN}");
    let rows: [(&[&str], &[&str]); 5] = [
        (&["cellgov", "--console-identity", GIVEN], &[GIVEN, PRINTED]),
        (&["cellgov", &joined], &[GIVEN, PRINTED]),
        (&["cellgov", "--console-identity"], &[]),
        (&["cellgov", "--console-identity", "x"], &[]),
        (&["cellgov", GIVEN], &[]),
    ];
    for (args, expected) in rows {
        let line: Vec<String> = args.iter().map(|arg| arg.to_string()).collect();
        assert_eq!(identities(&line), expected, "{args:?}");
    }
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
