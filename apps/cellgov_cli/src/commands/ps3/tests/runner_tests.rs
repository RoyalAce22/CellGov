//! `cellgov ps3`: each verb's flags against the runner's table, the
//! command each line maps to against the runner's own parse, the clap
//! pairings, and the status each runner failure maps to.

use std::collections::BTreeSet;
use std::ffi::OsString;
use std::path::PathBuf;

use cellgov_install::store::DEFAULT_VFS_ROOT;
use clap::Parser as _;
use runner_ps3::cli::Verb;
use runner_ps3::verbs::CaptureReport;
use strum::VariantArray as _;

use super::*;
use crate::cli::parse::Cli;
use crate::commands::ps3::Ps3Command;
use crate::commands::Command;

fn mapped(command: &Ps3Command, json: bool) -> RunnerCommand {
    match command {
        Ps3Command::Status(args) => runner_command(args, json),
        Ps3Command::Deploy(args) => runner_command(args, json),
        Ps3Command::Run(args) => runner_command(args, json),
        Ps3Command::Fetch(args) => runner_command(args, json),
        Ps3Command::Cleanup(args) => runner_command(args, json),
        Ps3Command::Capture(args) => runner_command(args, json),
        Ps3Command::Convert(args) => runner_command(args, json),
        Ps3Command::Unlock(args) => runner_command(args, json),
        Ps3Command::Peek(args) => runner_command(args, json),
    }
}

fn parsed(words: &[&str]) -> Result<Ps3Command, clap::Error> {
    let mut argv = vec!["cellgov", "ps3"];
    argv.extend_from_slice(words);
    match Cli::try_parse_from(argv)?.command {
        Command::Ps3(command) => Ok(command),
        other => panic!("{other:?}"),
    }
}

fn clap_flags(verb: &str) -> BTreeSet<String> {
    let tree = crate::cli::reference::command_tree();
    let command = tree
        .find_subcommand("ps3")
        .and_then(|ps3| ps3.find_subcommand(verb))
        .unwrap_or_else(|| panic!("cellgov ps3 has no {verb}"));
    command
        .get_arguments()
        .filter(|arg| !arg.is_global_set())
        .filter_map(|arg| arg.get_long())
        .filter(|long| *long != "help")
        .map(|long| format!("--{long}"))
        .collect()
}

#[test]
fn every_verb_takes_exactly_the_flags_the_runner_takes() {
    // The runner's `--json` maps to the global `--format json`.
    for verb in Verb::VARIANTS {
        let table: BTreeSet<String> = verb
            .flags()
            .iter()
            .filter(|flag| **flag != "--json")
            .map(|f| f.to_string())
            .collect();
        assert_eq!(clap_flags(verb.name()), table, "ps3 {}", verb.name());
    }
}

#[test]
fn the_noun_has_exactly_the_runners_verbs() {
    let tree = crate::cli::reference::command_tree();
    let ours: BTreeSet<&str> = tree
        .find_subcommand("ps3")
        .expect("cellgov ps3")
        .get_subcommands()
        .map(clap::Command::get_name)
        .filter(|name| *name != "help")
        .collect();
    let runner: BTreeSet<&str> = Verb::VARIANTS.iter().map(|v| v.name()).collect();
    assert_eq!(ours, runner);
}

const LINES: &[&[&str]] = &[
    &[
        "status",
        "--host",
        "192.0.2.2",
        "--profile",
        "fixture-cex",
        "--profiles",
        "profiles.toml",
        "--model",
        "CECH-2001A",
        "--cfw",
        "EvilNAT 4.93 PEX",
        "--debugger",
        "none",
    ],
    &[
        "deploy",
        "--manifest",
        "m.toml",
        "--reclaim",
        "--debugger",
        "attached",
        "--wait-cool",
    ],
    &[
        "run",
        "--manifest",
        "m.toml",
        "--poll-ms",
        "250",
        "--wait-cool",
    ],
    &[
        "fetch",
        "--manifest",
        "m.toml",
        "--out",
        "frame.bin",
        "--wait-cool",
    ],
    &["cleanup", "--manifest", "m.toml", "--host", "ps3"],
    &["deploy", "--case", "fam_one"],
    &["run", "--case", "fam_one"],
    &["fetch", "--case", "fam_one", "--out", "frame.bin"],
    &["cleanup", "--case", "fam_one"],
    &[
        "capture",
        "--case",
        "fam_one",
        "--harness-revision",
        "0123abcd",
    ],
    &[
        "capture",
        "--manifest",
        "m.toml",
        "--harness-revision",
        "0123abcd",
        "--out",
        "dir",
        "--poll-ms",
        "100",
        "--reclaim",
        "--keep-deployed",
        "--recapture",
        "--reason",
        "the SPU image changed",
        "--wait-cool",
    ],
    &[
        "convert",
        "--frame",
        "frame.bin",
        "--manifest",
        "m.toml",
        "--profile",
        "fixture-cex",
        "--profiles",
        "profiles.toml",
        "--out",
        "observation.json",
    ],
    &["unlock", "--host", "192.0.2.2"],
    &[
        "peek",
        "--host",
        "192.0.2.2",
        "--space",
        "lv2",
        "--width",
        "8",
        "--address",
        "0x8000000000354d98,0x8000000000354da0",
        "--reads",
        "3",
        "--out",
        "kernel.tsv",
    ],
];

#[test]
fn each_line_maps_to_the_command_the_runner_parses_from_it() {
    for words in LINES {
        let ours = mapped(
            &parsed(words).unwrap_or_else(|e| panic!("{words:?}: {e}")),
            false,
        );
        let args: Vec<OsString> = words.iter().map(OsString::from).collect();
        let theirs = runner_ps3::cli::parse(&args).expect("the runner parses it");
        assert_eq!(ours, theirs, "{words:?}");
    }
    let covered: BTreeSet<&str> = LINES.iter().map(|words| words[0]).collect();
    assert_eq!(covered.len(), Verb::VARIANTS.len(), "a line per verb");
}

#[test]
fn a_line_the_runner_refuses_is_a_usage_error_here() {
    for words in [
        &[
            "capture",
            "--manifest",
            "m",
            "--harness-revision",
            "x",
            "--recapture",
        ][..],
        &[
            "capture",
            "--manifest",
            "m",
            "--harness-revision",
            "x",
            "--reason",
            "why",
        ][..],
        &["status", "--debugger", "maybe"][..],
        &["run", "--manifest", "m", "--poll-ms", "0"][..],
        &["unlock", "--manifest", "m"][..],
        &[
            "peek",
            "--space",
            "lv3",
            "--width",
            "8",
            "--address",
            "0x10",
        ][..],
        &[
            "peek",
            "--space",
            "lv1",
            "--width",
            "3",
            "--address",
            "0x10",
        ][..],
        &["peek", "--space", "lv1", "--width", "1", "--address", "10"][..],
        &[
            "peek",
            "--space",
            "lv1",
            "--width",
            "1",
            "--address",
            "0x10",
            "--reads",
            "0",
        ][..],
        &[
            "peek",
            "--space",
            "lv1",
            "--width",
            "1",
            "--address",
            "0x10",
            "--address",
            "0x20",
        ][..],
    ] {
        let error = parsed(words).expect_err("refused");
        assert_eq!(error.exit_code(), exit_codes::USAGE, "{words:?}: {error}");
        let args: Vec<OsString> = words.iter().map(OsString::from).collect();
        assert!(
            runner_ps3::cli::parse(&args).is_err(),
            "{words:?}: the runner refuses it too"
        );
    }
}

#[test]
fn both_or_neither_of_manifest_and_case_is_a_usage_error_here() {
    // The runner checks `--manifest` against `--case` after parsing.
    use clap::error::ErrorKind;
    let both = ["--manifest", "m.toml", "--case", "fam_one"];
    let lines: [(&[&str], &[&str]); 5] = [
        (&["deploy"], &[]),
        (&["run"], &[]),
        (&["fetch"], &["--out", "frame.bin"]),
        (&["cleanup"], &[]),
        (&["capture"], &["--harness-revision", "0123abcd"]),
    ];
    for (verb, rest) in lines {
        for (target, kind) in [
            (&both[..], ErrorKind::ArgumentConflict),
            (&[][..], ErrorKind::MissingRequiredArgument),
        ] {
            let words: Vec<&str> = [verb, target, rest].concat();
            let error = parsed(&words).expect_err("refused");
            assert_eq!(error.kind(), kind, "{words:?}: {error}");
            assert_eq!(error.exit_code(), exit_codes::USAGE, "{words:?}: {error}");
        }
    }
}

#[test]
fn each_runner_failure_maps_to_its_status() {
    let io = || std::io::Error::from(std::io::ErrorKind::NotFound);
    let cases: Vec<(RunnerPs3Error, i32)> = vec![
        (RunnerPs3Error::Usage("no --host".to_string()), 2),
        (
            RunnerPs3Error::from(ConsoleError::OperatorMissing {
                field: "model",
                flag: "--model",
            }),
            2,
        ),
        (
            RunnerPs3Error::LocalRead {
                path: PathBuf::from("frame.bin"),
                source: io(),
            },
            1,
        ),
        (
            RunnerPs3Error::from(
                cellgov_compare::manifest::parse_console("[test]").expect_err("no observe"),
            ),
            1,
        ),
        (
            RunnerPs3Error::from(
                cellgov_compare::hardware_capture::HardwareCaptureError::LooseFile(PathBuf::from(
                    "ps3/observation.json",
                )),
            ),
            1,
        ),
        (
            RunnerPs3Error::from(ConsoleProfileError::Io {
                path: PathBuf::from("console_profiles.toml"),
                source: io(),
            }),
            1,
        ),
        (
            RunnerPs3Error::from(ConsoleProfileError::from(
                toml::from_str::<toml::Table>("=").expect_err("bad toml"),
            )),
            1,
        ),
        (
            RunnerPs3Error::from(ConsoleProfileError::UnknownReference("x".to_string())),
            1,
        ),
        (
            RunnerPs3Error::from(ConsoleProfileError::NoModels("x".to_string())),
            1,
        ),
        (
            RunnerPs3Error::from(ConsoleProfileError::LoadLimits("x".to_string())),
            1,
        ),
        (
            RunnerPs3Error::LocalWrite {
                path: PathBuf::from("out"),
                source: io(),
            },
            1,
        ),
        (RunnerPs3Error::HostClock, 1),
        (
            RunnerPs3Error::NoSharedInputs {
                test_dir: PathBuf::from("tests/micro/probe"),
                common: PathBuf::from("tests/micro/probe/../../support/common"),
            },
            1,
        ),
        (
            RunnerPs3Error::from(serde_json::from_str::<u8>("x").expect_err("not json")),
            1,
        ),
        (
            RunnerPs3Error::Refused {
                reason: "a result file remains".to_string(),
                clear_with: "cellgov ps3 cleanup".to_string(),
            },
            50,
        ),
        (
            RunnerPs3Error::TestNotDeployed {
                game_dir: "/dev_hdd0/game/CGOV00001".to_string(),
                named: "fam_two".to_string(),
                deployed: Some("fam_one".to_string()),
                clear_with: "cellgov ps3 cleanup, then cellgov ps3 deploy".to_string(),
            },
            50,
        ),
        (
            RunnerPs3Error::from(LeaseError::Held {
                host: "192.0.2.2".to_string(),
                holder: "pid=1 holder=x".to_string(),
                unlock_with: "cellgov ps3 unlock --host 192.0.2.2".to_string(),
            }),
            50,
        ),
        (
            RunnerPs3Error::from(ConsoleError::Contradiction {
                field: "model",
                page: "CECH-2501A".to_string(),
                operator: "CECH-2001A".to_string(),
            }),
            50,
        ),
        (
            RunnerPs3Error::from(ConsoleProfileError::Mismatch {
                profile: "fixture-cex".to_string(),
                mismatches: Vec::new(),
                satisfied: Vec::new(),
            }),
            50,
        ),
        (
            RunnerPs3Error::from(ConsoleProfileError::UnknownProfile {
                claimed: "cech25".to_string(),
                known: "fixture-cex".to_string(),
            }),
            50,
        ),
        (
            RunnerPs3Error::from(LoadError::Full {
                free_bytes: 1,
                required_bytes: 2,
            }),
            50,
        ),
        (
            RunnerPs3Error::from(runner_ps3::transport::TransportError::ReplyTruncated),
            51,
        ),
        (
            RunnerPs3Error::from(LoadError::Unstated("CPU temperature")),
            51,
        ),
        (
            RunnerPs3Error::from(LeaseError::Transport(
                runner_ps3::transport::TransportError::ReplyTruncated,
            )),
            51,
        ),
        (
            RunnerPs3Error::from(ConsoleError::PageMissing { field: "firmware" }),
            51,
        ),
        (
            RunnerPs3Error::Timeout {
                result_path: "/dev_hdd0/tmp/cgov_x.bin".to_string(),
                timeout_ms: 30_000,
            },
            52,
        ),
        (RunnerPs3Error::NotStarted { timeout_ms: 30_000 }, 52),
        (RunnerPs3Error::StillRunning { timeout_ms: 30_000 }, 52),
        (RunnerPs3Error::Frame("magic absent".to_string()), 53),
        (
            RunnerPs3Error::Cleanup {
                remaining: "/dev_hdd0/game/CGOV00001".to_string(),
            },
            54,
        ),
        (
            RunnerPs3Error::from(QueueError::Timeout {
                dir: PathBuf::from("queue"),
                waited_ms: 1,
                ahead: 1,
                holder: "pid 1".to_string(),
            }),
            50,
        ),
        (
            RunnerPs3Error::from(QueueError::ConsoleDown {
                cause: "the status page did not answer".to_string(),
            }),
            51,
        ),
        (
            RunnerPs3Error::from(QueueError::Io {
                path: PathBuf::from("queue"),
                source: io(),
            }),
            1,
        ),
        (
            RunnerPs3Error::from(QueueError::GuardBusy {
                path: PathBuf::from("queue/guard"),
                tries: 1,
            }),
            1,
        ),
        (
            RunnerPs3Error::from(LedgerError::Disagree {
                reason: "row 1".to_string(),
            }),
            1,
        ),
        (
            RunnerPs3Error::from(LedgerError::Malformed {
                file: runner_ps3::ledger::STOP_LIST,
                line: 2,
                reason: "3 fields".to_string(),
            }),
            1,
        ),
        (
            RunnerPs3Error::from(LedgerError::Io {
                path: PathBuf::from("console_crashes.tsv"),
                source: io(),
            }),
            1,
        ),
        (
            RunnerPs3Error::from(LedgerError::Suite(
                cellgov_micro_suite::SuiteError::Ungrouped(PathBuf::from("lv1_walk")),
            )),
            1,
        ),
        (
            RunnerPs3Error::from(LedgerError::UndeclaredSpace {
                file: "lv1_walk/peek/profile/walk.tsv".to_string(),
            }),
            1,
        ),
        (
            RunnerPs3Error::from(LedgerError::Listed {
                space: runner_ps3::peek::Space::Lv2,
                first: 0x8000_0000_0f00_0000,
                last: 0x8000_0000_0f00_01ff,
                listed: runner_ps3::ledger::StopRange {
                    space: runner_ps3::peek::Space::Lv2,
                    first: 0x8000_0000_0f00_0000,
                    last: 0x8000_0000_0f03_ffff,
                    status: runner_ps3::ledger::Status::Suspected,
                },
            }),
            50,
        ),
        (
            RunnerPs3Error::from(LedgerError::NoLv1Bound {
                first: 0x37_4000,
                last: 0x37_41ff,
            }),
            50,
        ),
        (
            RunnerPs3Error::from(LedgerError::OutsideLv1Ram {
                first: 0x1000_0000,
                last: 0x1000_01ff,
                end: 0x1000_0000,
                source_dir: "tests/micro/ram".to_string(),
            }),
            50,
        ),
        (
            RunnerPs3Error::from(runner_ps3::peek::PeekError::NotServed {
                path: "/peek.lv1?0000000000374000".to_string(),
            }),
            51,
        ),
    ];
    assert_eq!(cases.len(), 43);
    for (error, code) in &cases {
        assert_eq!(exit_code(error), *code, "{error}");
    }
}

#[test]
fn the_help_names_every_status_in_the_band() {
    for code in [
        EXIT_REFUSED,
        EXIT_TRANSPORT,
        EXIT_TIMEOUT,
        EXIT_FRAME,
        EXIT_CLEANUP,
    ] {
        assert!(
            EXIT_CODES.contains(&format!("\n  {code}  ")),
            "{code} is missing from:\n{EXIT_CODES}"
        );
    }
}

#[test]
fn format_json_is_the_runners_json_flag_on_every_verb_but_convert() {
    for words in LINES.iter().filter(|words| words[0] != "convert") {
        let mut argv = vec!["cellgov", "--format", "json", "ps3"];
        argv.extend_from_slice(words);
        let cli = Cli::try_parse_from(&argv).unwrap_or_else(|e| panic!("{argv:?}: {e}"));
        assert_eq!(
            crate::cli::parse::global_refusal(&cli),
            None,
            "{argv:?} reads --format"
        );
        let Command::Ps3(command) = &cli.command else {
            panic!("{argv:?}");
        };
        let mut runner_words: Vec<&str> = words.to_vec();
        runner_words.push("--json");
        let args: Vec<OsString> = runner_words.iter().map(OsString::from).collect();
        assert_eq!(
            mapped(command, true),
            runner_ps3::cli::parse(&args).expect("the runner parses it"),
            "{argv:?}"
        );
    }
    let convert = Cli::try_parse_from([
        "cellgov",
        "--format",
        "json",
        "ps3",
        "convert",
        "--frame",
        "f",
        "--manifest",
        "m",
    ])
    .expect("clap parses it");
    assert_eq!(
        crate::cli::parse::global_refusal(&convert),
        Some(crate::cli::parse::GlobalRefusal::Unread("--format")),
        "convert prints JSON already"
    );
}

#[test]
fn the_json_of_a_report_names_no_directory_of_the_host() {
    let host = Path::new(if cfg!(windows) {
        r"Q:\invented owner"
    } else {
        "/invented owner"
    });
    let checkout = host.join("checkout").join("apps").join("..");
    let capture = Path::new("tests").join("micro").join("ps3");
    let cwd = std::env::current_dir().expect("a directory");
    let rows = [
        (checkout.clone(), PathBuf::from(".")),
        (checkout.join(&capture), capture.clone()),
        (
            cwd.join(DEFAULT_VFS_ROOT).join("a"),
            PathBuf::from(format!("<cwd>/{DEFAULT_VFS_ROOT}/a")),
        ),
        (host.join("captures"), PathBuf::from("<path>/captures")),
        (capture.clone(), capture),
    ];
    for (out, printed) in rows {
        let captured = |out| Report::Console {
            capture: Some(CaptureReport {
                capture_id: "probe-0123456789ab".to_string(),
                out,
                replaced: None,
            }),
            transcript: vec!["#0001 > GET /cpursx.ps3".to_string()],
        };
        let peeked = |out| Report::Peek {
            tsv: "address\n".to_string(),
            out: Some(out),
        };
        for report in [&captured as &dyn Fn(PathBuf) -> Report, &peeked] {
            assert_eq!(
                lines_of(report(out.clone()), &checkout, true).expect("JSON"),
                report(printed.clone()).render(true).expect("JSON"),
                "{}",
                out.display()
            );
            assert_eq!(
                lines_of(report(out.clone()), &checkout, false).expect("text"),
                report(out.clone()).render(false).expect("text")
            );
        }
    }
}

fn occupied() -> Reclaim {
    Reclaim {
        game_dir: "/dev_hdd0/game/CGOV00001".to_string(),
        contents: vec![
            "/dev_hdd0/game/CGOV00001/PARAM.SFO".to_string(),
            "/dev_hdd0/game/CGOV00001/USRDIR/EBOOT.BIN".to_string(),
        ],
    }
}

#[test]
fn the_reclaim_question_names_the_directory_and_everything_in_it() {
    assert_eq!(
        reclaim_question(&occupied()),
        [
            "--reclaim empties /dev_hdd0/game/CGOV00001 on the console, removing:",
            "  /dev_hdd0/game/CGOV00001/PARAM.SFO",
            "  /dev_hdd0/game/CGOV00001/USRDIR/EBOOT.BIN",
            "empty it?",
        ]
        .join("\n")
    );
}

#[test]
fn yes_reclaims_and_no_input_is_a_usage_error_naming_both_ways_out() {
    let yes = Answers {
        yes: true,
        no_input: false,
    };
    assert!(may_reclaim(yes)(&occupied()).expect("--yes answers"));
    let no_input = Answers {
        yes: false,
        no_input: true,
    };
    let error = may_reclaim(no_input)(&occupied()).expect_err("cannot ask");
    assert_eq!(exit_code(&error), exit_codes::USAGE);
    let message = error.to_string();
    assert!(
        message.contains("/dev_hdd0/game/CGOV00001/PARAM.SFO"),
        "{message}"
    );
    assert!(message.contains("--no-input"), "{message}");
    assert!(
        message.ends_with(
            "pass --yes to answer it, or rerun without --reclaim to leave the directory"
        ),
        "{message}"
    );
}
