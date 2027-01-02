use std::rc::Rc;

use cellgov_boot::GuestProcess;
use cellgov_event::UnitId;
use cellgov_testkit::scratch::scratch_labeled;

use super::*;
use crate::cli::parse::{global_refusal, try_parse};
use crate::commands::boot::BootCommand;
use crate::commands::dev::DevCommand;
use crate::commands::Command;

const CONSOLE: GuestStream = GuestStream::LogicalConsole;

const fn tty(unit: u64, channel: u32) -> GuestStream {
    GuestStream::Tty {
        process: GuestProcess::Id(1),
        unit: Some(UnitId::new(unit)),
        channel,
    }
}

/// Channel 0 of `process` on a real kernel, which gives no unit.
const fn on_kernel(process: GuestProcess) -> GuestStream {
    GuestStream::Tty {
        process,
        unit: None,
        channel: 0,
    }
}

/// Keeps what a [`GuestOutput`] shows.
#[derive(Clone, Default)]
struct Terminal(Rc<RefCell<Vec<u8>>>);

impl Terminal {
    fn text(&self) -> String {
        String::from_utf8(self.0.borrow().clone()).expect("only ASCII reaches the terminal")
    }
}

impl Write for Terminal {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.borrow_mut().extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// An output that shows to a [`Terminal`] and saves nothing.
fn on_terminal() -> (GuestOutput, Terminal) {
    let terminal = Terminal::default();
    let output = GuestOutput::to(vec![Box::new(ShownText::new(terminal.clone()))]);
    (output, terminal)
}

#[test]
fn each_write_sequence_shows_as_prefixed_lines_of_safe_text() {
    let long = [b'a'; LINE_CHARS];
    let split = format!("guest: {}\nguest: a\n", "a".repeat(LINE_CHARS));
    let full = format!("guest: {}\n", "a".repeat(LINE_CHARS));
    // One stream more than the open lines, then more text of the first one.
    let mut streams: Vec<(GuestStream, &[u8])> = Vec::new();
    for channel in 0..=OPEN_LINES as u32 {
        streams.push((tty(1, channel), b"x"));
    }
    streams.push((tty(1, 0), b"y\n"));
    let released = format!("{}guest: y\nguest: x\n", "guest: x\n".repeat(OPEN_LINES));
    type Writes<'a> = &'a [(GuestStream, &'a [u8])];
    let rows: &[(&str, Writes<'_>, &str)] = &[
        ("no text", &[(CONSOLE, b"")], ""),
        (
            "two lines in one write",
            &[(CONSOLE, b"one\ntwo\n")],
            "guest: one\nguest: two\n",
        ),
        (
            "one line in pieces",
            &[(CONSOLE, b"lv2(2)"), (CONSOLE, b": text"), (CONSOLE, b"\n")],
            "guest: lv2(2): text\n",
        ),
        ("an empty line", &[(CONSOLE, b"\n")], "guest: \n"),
        (
            "a line with no end",
            &[(CONSOLE, b"done\nhalf")],
            "guest: done\nguest: half\n",
        ),
        (
            "a tab and the ends of printable ASCII",
            &[(CONSOLE, b"a\tb ~\\\n")],
            "guest: a\tb ~\\\n",
        ),
        (
            "control bytes, a carriage return, DEL and high bytes",
            &[(CONSOLE, b"\0\x07\x08\r\x1f\x7f\x80\x9b\xff\n")],
            "guest: \\x00\\x07\\x08\\x0d\\x1f\\x7f\\x80\\x9b\\xff\n",
        ),
        (
            "an escape sequence",
            &[(CONSOLE, b"\x1b[2J\x1b]0;title\x07\n")],
            "guest: \\x1b[2J\\x1b]0;title\\x07\n",
        ),
        (
            "partial lines of two units",
            &[
                (tty(1, 0), b"one "),
                (tty(2, 0), b"two\n"),
                (tty(1, 0), b"line\n"),
            ],
            "guest: two\nguest: one line\n",
        ),
        (
            "partial lines of two channels",
            &[
                (tty(1, 0), b"out"),
                (tty(1, 1), b"err"),
                (tty(1, 1), b"or\n"),
            ],
            "guest: error\nguest: out\n",
        ),
        (
            "partial lines of two processes on a real kernel",
            &[
                (on_kernel(GuestProcess::Id(1)), b"one "),
                (on_kernel(GuestProcess::Id(2)), b"two\n"),
                (on_kernel(GuestProcess::Unknown), b"three\n"),
                (on_kernel(GuestProcess::Id(1)), b"line\n"),
            ],
            "guest: two\nguest: three\nguest: one line\n",
        ),
        (
            "a line of the cap",
            &[(CONSOLE, &long), (CONSOLE, b"\n")],
            &full,
        ),
        (
            "a line past the cap",
            &[(CONSOLE, &long), (CONSOLE, b"a\n")],
            &split,
        ),
        ("a partial line past the open lines", &streams, &released),
    ];
    for (name, writes, expected) in rows {
        let (output, terminal) = on_terminal();
        for (stream, bytes) in *writes {
            output.write(*stream, bytes);
        }
        output.finish().expect("no raw file to refuse");
        assert_eq!(terminal.text(), *expected, "{name}");
    }
}

#[test]
fn a_line_shows_at_its_end_and_a_partial_line_shows_once_at_the_finish_or_the_drop() {
    let (output, terminal) = on_terminal();
    output.write(CONSOLE, b"whole\npart");
    assert_eq!(terminal.text(), "guest: whole\n");
    output.finish().expect("no raw file to refuse");
    assert_eq!(terminal.text(), "guest: whole\nguest: part\n");
    output.write(CONSOLE, b"last");
    drop(output);
    assert_eq!(terminal.text(), "guest: whole\nguest: part\nguest: last\n");
}

/// The guest output options of `argv` and whether it gives `--quiet`.
fn parsed(argv: &[&str]) -> (GuestOutputArgs, bool) {
    let argv: Vec<String> = argv.iter().map(|arg| arg.to_string()).collect();
    let cli = try_parse(&argv).unwrap_or_else(|e| panic!("{argv:?}: {e}"));
    assert_eq!(global_refusal(&cli), None, "{argv:?}");
    let args = match cli.command {
        Command::Boot(BootCommand::Run(args)) => args.guest_output,
        Command::Dev(DevCommand::RepositoryCensus(args)) => args.guest_output,
        _ => panic!("{argv:?} parsed as another command"),
    };
    (args, cli.globals.quiet)
}

#[test]
fn both_boots_show_the_text_by_default_and_each_mute_flag_leaves_the_raw_file_whole() {
    let scratch = scratch_labeled("guest_output_raw");
    let raw = scratch.join("guest.bin").to_string_lossy().into_owned();
    let bytes = b"text\r\n\x1b[2J\0\xff part";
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
    for boot in boots {
        for (mute, shows) in [
            (None, true),
            (Some("--no-guest-output"), false),
            (Some("--quiet"), false),
        ] {
            let mut argv = boot.to_vec();
            argv.extend(mute);
            let (args, quiet) = parsed(&argv);
            let output = GuestOutput::open(&args, quiet, &[]).expect("no raw file to create");
            // The terminal is the only receiver of a boot with no raw file.
            let receivers = output.receivers.borrow().len();
            assert_eq!(receivers, usize::from(shows), "{argv:?}");

            argv.extend(["--guest-output", &raw]);
            let (args, quiet) = parsed(&argv);
            let terminal = Terminal::default();
            let output = GuestOutput::open_on(|| terminal.clone(), &args, quiet, &[])
                .expect("create the raw file");
            output.write(tty(1, 0), &bytes[..7]);
            output.write(CONSOLE, &bytes[7..]);
            output.finish().expect("write the raw file");
            assert_eq!(std::fs::read(&raw).expect("read it"), bytes, "{argv:?}");
            // The first write leaves its escape byte on an open line.
            let shown = "guest: text\\x0d\nguest: [2J\\x00\\xff part\nguest: \\x1b\n";
            assert_eq!(terminal.text(), if shows { shown } else { "" }, "{argv:?}");
        }
    }
}

#[test]
fn a_raw_file_that_cannot_be_created_or_written_names_its_path_and_the_text_still_shows() {
    let scratch = scratch_labeled("guest_output_refused");
    let path = scratch.join("absent").join("guest.bin");
    let args = GuestOutputArgs {
        no_guest_output: false,
        guest_output: Some(path.clone()),
    };
    let error = GuestOutput::open(&args, true, &[]).err();
    let error = error.expect("no directory");
    assert!(matches!(&error, GuestOutputError::Write { path: named, .. } if *named == path));

    // A file open for reads only refuses each write.
    let path = scratch.join("guest.bin");
    std::fs::write(&path, b"old").expect("write a file");
    let terminal = Terminal::default();
    let raw = RawFile {
        path: path.clone(),
        file: File::open(&path).expect("open it"),
        notice: terminal.clone(),
        refused: None,
    };
    let shown = ShownText::new(terminal.clone());
    let output = GuestOutput::to(vec![Box::new(raw), Box::new(shown)]);
    output.write(CONSOLE, b"ne");
    // The terminal has the refusal before the boot ends, and only once.
    let notice = terminal.text();
    output.write(CONSOLE, b"w");
    let error = output.finish().expect_err("read only");
    assert!(matches!(&error, GuestOutputError::Write { path: named, .. } if *named == path));
    assert_eq!(notice, format!("{error}\n"));
    assert_eq!(terminal.text(), format!("{notice}guest: new\n"));
}

#[test]
fn a_raw_file_that_the_boot_also_reads_or_writes_is_refused_and_keeps_its_bytes() {
    let scratch = scratch_labeled("guest_output_shared");
    let path = scratch.join(cellgov_lv1_archive::REPOSITORY_READ.file());
    let tables = path.parent().expect("the table is in a directory");
    std::fs::create_dir_all(tables).expect("create it");
    std::fs::write(&path, b"old").expect("write a file");
    let raw = path.to_string_lossy().into_owned();
    let raw = raw.as_str();
    let dir = scratch.to_string_lossy().into_owned();
    let title: &[&str] = &["boot", "run", "--title", "t"];
    let census: &[&str] = &[
        "dev",
        "repository-census",
        "--fw",
        "4.93",
        "--pup-sha256",
        "0",
    ];
    let rows: &[(&str, &[&str], &[&str])] = &[
        (
            "--observation-manifest",
            title,
            &["--save-observation", "other", "--observation-manifest", raw],
        ),
        ("--save-boot-summary", title, &["--save-boot-summary", raw]),
        ("--save-observation", title, &["--save-observation", raw]),
        (
            "--save-operand-profile",
            title,
            &["--save-operand-profile", raw],
        ),
        (
            "--save-spu-local-store",
            title,
            &["--save-spu-local-store", raw],
        ),
        ("--save-state-trace", title, &["--save-state-trace", raw]),
        (
            "--title-manifest",
            &["boot", "run"],
            &["--title-manifest", raw],
        ),
        // The value of the variable is `raw` in these rows.
        ("CELLGOV_HLE_RETURN_WATCH_PATH", title, &[]),
        ("CELLGOV_STORE_WATCH_PATH", title, &[]),
        ("CELLGOV_VALUE_SAMPLE_PATH", title, &[]),
        ("the executable", title, &[raw]),
        ("the kernel", census, &[raw]),
        (
            "the repository read table",
            census,
            &["kernel.elf", "--output-dir", &dir],
        ),
    ];
    for (role, command, files) in rows {
        let argv: Vec<String> = [&["cellgov"][..], *command, *files, &["--guest-output", raw]]
            .concat()
            .into_iter()
            .map(str::to_string)
            .collect();
        let cli = try_parse(&argv).unwrap_or_else(|e| panic!("{argv:?}: {e}"));
        let opened = match cli.command {
            Command::Boot(BootCommand::Run(args)) => {
                let elf = args.elf_path.as_deref().unwrap_or("title.elf");
                let others = args.named_files(elf, |name| (name == *role).then(|| raw.into()));
                GuestOutput::open(&args.guest_output, true, &others)
            }
            Command::Dev(DevCommand::RepositoryCensus(args)) => {
                crate::commands::dev::repository_census::open_guest_output(&args, true)
            }
            _ => panic!("{argv:?} parsed as another command"),
        };
        match opened.err() {
            Some(GuestOutputError::SharedFile { role: found, .. }) => assert_eq!(found, *role),
            other => panic!("{role}: {other:?}"),
        }
        assert_eq!(std::fs::read(&path).expect("read it"), b"old", "{role}");
    }

    // Two spellings of a new file, which differ while no file exists. On
    // Windows the second spelling changes the case, because Windows removes a
    // `..` from an absolute path by itself. Only a Windows host ignores the
    // case.
    let other = if cfg!(windows) {
        tables.join("NEW.BIN")
    } else {
        tables.join("..").join("tables").join("new.bin")
    };
    let args = GuestOutputArgs {
        no_guest_output: false,
        guest_output: Some(tables.join("new.bin")),
    };
    let opened = GuestOutput::open(&args, true, &[("another output", other)]);
    assert!(matches!(
        opened.err(),
        Some(GuestOutputError::SharedFile {
            role: "another output",
            ..
        })
    ));
}

#[test]
fn each_path_option_of_boot_run_is_a_named_file() {
    // `--guest-output` can empty a file that `named_files` does not list, so
    // each new option that names a file must be in that list.
    let tree = crate::cli::reference::command_tree();
    let run = tree
        .find_subcommand("boot")
        .and_then(|boot| boot.find_subcommand("run"))
        .expect("boot run");
    let options: Vec<&str> = run
        .get_arguments()
        .filter(|arg| {
            arg.get_value_names()
                .is_some_and(|names| names.iter().any(|name| name.as_str() == "PATH"))
        })
        .filter_map(|arg| arg.get_long())
        .collect();
    assert!(options.contains(&"save-observation"), "{options:?}");
    for long in options {
        let flag = format!("--{long}");
        let mut argv = vec!["cellgov", "boot", "run", &flag, "named"];
        if long != "title-manifest" {
            argv.extend(["--title", "t"]);
        }
        if long == "observation-manifest" {
            argv.extend(["--save-observation", "other"]);
        }
        let argv: Vec<String> = argv.into_iter().map(str::to_string).collect();
        let cli = try_parse(&argv).unwrap_or_else(|e| panic!("{argv:?}: {e}"));
        let Command::Boot(BootCommand::Run(args)) = cli.command else {
            panic!("{argv:?} parsed as another command");
        };
        let named = args.named_files("title.elf", |_| None);
        assert!(
            named.iter().any(|(role, _)| *role == flag),
            "{flag}: {named:?}"
        );
    }
}
