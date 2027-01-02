use std::path::PathBuf;

use cellgov_log::{KERNEL_FILE, LATEST_FILE, LOG_FILE, TIMELINE_FILE};
use cellgov_testkit::scratch::scratch_labeled;

use super::super::{close, err_block, err_line, out_block, show_block, show_line, warn_line};
use super::*;
use crate::cli::parse::try_parse;
use crate::commands::boot::{BootCommand, BootLogArgs};
use crate::commands::dev::DevCommand;
use crate::commands::Command;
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
    const STEP: usize = "           0 ".len();
    let scratch = scratch_labeled("boot_log_process");
    let dir = scratch.join("log");
    hold();
    warn_line("log test: held");
    let log = open(&dir, &Subject::default(), Level::Info).expect("open the log");
    let guest = GuestOutput::to(vec![Box::new(Refuses)]).with_log(Some(log));
    println!("log test: outcome {}", dir.display());
    eprintln!("log test: more");
    let block = ["", "log test: one", "  | log test", ""].map(str::to_string);
    out_block(Level::Info, &block);
    err_block(Level::Error, &block[..2]);
    err_line(Level::Error, "");
    // Lines with a host time have no copy.
    show_line("log test: 1.0 s");
    show_block(&block);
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
        std::fs::read(run.join(KERNEL_FILE)).unwrap(),
        b"lv2(2): \x1b\r\n"
    );
    let own = |file: &str| -> Vec<String> {
        let log = std::fs::read_to_string(run.join(file)).expect("read a log");
        let texts = log.lines().filter_map(|line| line.get(STEP..));
        let own = texts.filter(|text| text.contains("log test") || text.contains("kernel: "));
        own.map(str::to_string).collect()
    };
    let mut printed = vec![
        "WARN  log test: held",
        "INFO  log test: outcome ..",
        "INFO  log test: more",
        "INFO  log test: one",
        "|   | log test",
        "ERROR log test: one",
        "FATAL log test: at Fatal",
        "ERROR log test: at Error",
        "WARN  log test: at Warn",
        "INFO  log test: at Info",
        r"TEXT  kernel: lv2(2): \x1b",
        "WARN  log test: refused",
    ];
    assert_eq!(own(TIMELINE_FILE), printed);
    printed.retain(|line| !line.starts_with("TEXT"));
    assert_eq!(own(LOG_FILE), printed);
    let head = std::fs::read_to_string(run.join(LOG_FILE)).unwrap();
    let version = format!("version   {}, commit ", env!("CARGO_PKG_VERSION"));
    assert!(head.lines().nth(1).unwrap().starts_with(&version), "{head}");
}

#[test]
fn each_stream_of_the_guest_has_the_source_that_wrote_it() {
    let tty = |process, unit| GuestStream::Tty {
        process,
        unit,
        channel: 3,
    };
    let game = |process| TextSource::Game {
        process,
        channel: 3,
    };
    let id = GuestProcess::Id(0x100_0300);
    let unit = Some(cellgov_event::UnitId::new(1));
    let rows = [
        (GuestStream::LogicalConsole, TextSource::Kernel),
        (tty(id, None), game(Some(0x100_0300))),
        // The threads of a process share a line.
        (tty(id, unit), game(Some(0x100_0300))),
        (tty(GuestProcess::Unknown, unit), game(None)),
    ];
    for (stream, source) in rows {
        assert_eq!(source_of(stream), source);
    }
}

/// The log options of the boot `argv`.
fn log_args(argv: &[&str]) -> Result<BootLogArgs, clap::Error> {
    let argv: Vec<String> = argv.iter().map(|arg| arg.to_string()).collect();
    Ok(match try_parse(&argv)?.command {
        Command::Boot(BootCommand::Run(args)) => args.log,
        Command::Dev(DevCommand::RepositoryCensus(args)) => args.log,
        _ => panic!("{argv:?} parsed as another command"),
    })
}

#[test]
fn both_boots_log_at_info_beside_the_vfs_root_unless_a_flag_changes_it() {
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
        // Whether the log is off, and its folder.
        let with = |extra: &[&str]| -> Result<(bool, PathBuf), clap::error::ErrorKind> {
            let log = log_args(&[boot, extra].concat()).map_err(|error| error.kind())?;
            Ok((log.no_log, log.directory(&root)))
        };
        let beside = Path::new("store").join("log");
        assert_eq!(with(&["--quiet"]), Ok((false, beside.clone())));
        let moved = with(&["--log-dir", "elsewhere"]);
        assert_eq!(moved, Ok((false, PathBuf::from("elsewhere"))));
        assert_eq!(with(&["--no-log"]), Ok((true, beside)));
        assert_eq!(
            with(&["--no-log", "--log-dir", "elsewhere"]).unwrap_err(),
            clap::error::ErrorKind::ArgumentConflict
        );

        let level = |extra: &[&str]| -> Result<Level, clap::Error> {
            Ok(log_args(&[boot, extra].concat())?.log_level.into())
        };
        assert_eq!(level(&[]).expect("a boot"), Level::Info);
        for (name, expected) in [
            ("fatal", Level::Fatal),
            ("error", Level::Error),
            ("warn", Level::Warn),
            ("info", Level::Info),
            ("debug", Level::Debug),
            ("trace", Level::Trace),
        ] {
            assert_eq!(level(&["--log-level", name]).expect(name), expected);
        }
        let refused = level(&["--log-level", "loud"]).expect_err("no such level");
        assert_eq!(refused.exit_code(), crate::cli::exit_codes::USAGE);
        let text = refused.to_string();
        let levels = "[possible values: fatal, error, warn, info, debug, trace]";
        assert!(text.contains(levels), "{text}");
    }
}
