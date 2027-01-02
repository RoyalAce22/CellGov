use std::path::PathBuf;

use super::super::harness::run_inner;
use super::*;
use crate::cli::parse::try_parse;
use crate::commands::dev::fuzz::FuzzArgs;
use crate::commands::dev::DevCommand;
use crate::commands::Command;

fn parse(argv: &[&str]) -> FuzzArgs {
    let mut args = vec!["cellgov", "dev", "fuzz"];
    args.extend_from_slice(argv);
    let cli = try_parse(&args.iter().map(ToString::to_string).collect::<Vec<_>>())
        .expect("the reading command parses");
    let Command::Dev(DevCommand::Fuzz(fuzz)) = cli.command else {
        panic!("fuzz must remain a dev command");
    };
    fuzz
}

fn read_error(what: &'static str) -> FuzzCliError {
    FuzzCliError::Read {
        what,
        path: PathBuf::from("in.json"),
        source: std::io::Error::new(std::io::ErrorKind::PermissionDenied, "denied"),
    }
}

#[test]
fn each_read_noun_keeps_its_former_message() {
    let messages: Vec<String> = ["reference", "census", "artifact", "evaluation results"]
        .into_iter()
        .map(|what| read_error(what).to_string())
        .collect();
    assert_eq!(
        messages,
        [
            "fuzz: reference read in.json: denied",
            "fuzz: census read in.json: denied",
            "fuzz: artifact read in.json: denied",
            "fuzz: evaluation results read in.json: denied",
        ]
    );
}

#[test]
fn each_command_names_the_input_file_it_could_not_read() {
    const ABSENT: &str = "absent-fuzz-read-input.json";
    let cases: [(&str, &[&str]); 5] = [
        (
            "reference",
            &[
                "ppu-instruction",
                "--replay-case",
                "1",
                "--workers",
                "1",
                "--reference",
                ABSENT,
            ],
        ),
        ("census", &["census-merge", ABSENT]),
        ("artifact", &["replay", "--artifact", ABSENT]),
        (
            "artifact",
            &[
                "promote",
                "--artifact",
                ABSENT,
                "--regressions",
                "absent-fuzz-read-regressions",
                "--name",
                "absent",
                "--summary",
                "nothing",
            ],
        ),
        (
            "evaluation results",
            &["compare", "--baseline", ABSENT, "--candidate", ABSENT],
        ),
    ];
    for (noun, argv) in cases {
        let error = run_inner(&parse(argv)).expect_err("an absent input file is refused");
        let FuzzCliError::Read { what, .. } = &error else {
            panic!("{argv:?} must fail its input read, got: {error}");
        };
        assert_eq!(*what, noun, "{argv:?}");
        let prefix = format!("fuzz: {noun} read {ABSENT}: ");
        assert!(error.to_string().starts_with(&prefix), "{error}");
    }
}

#[test]
fn a_read_failure_is_a_failed_operation_not_usage() {
    let error = read_error("census");
    assert!(!error.is_usage());
    assert_eq!(error.exit_code(), exit_codes::FAILED);
}
