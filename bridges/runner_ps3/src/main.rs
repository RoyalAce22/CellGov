//! `runner_ps3`: the standalone front end to the PS3 runner.
//!
//! The verbs live in the library's `verbs` module. This binary reads
//! the command line and the two variables, names the hot-marker
//! directory, the lease holder and the host-wide console queue, supplies
//! the real console, sleep and clock, and prints the report. A
//! failure prints what the verb produced, then its message, and exits
//! with its class's code.

#![allow(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "CLI binary: stdout carries the report, stderr the diagnostic"
)]

use std::ffi::OsString;
use std::path::Path;
use std::process::ExitCode as ProcessExit;

use runner_ps3::cli;
use runner_ps3::verbs::{self, Context, Failure};
use runner_ps3::ExitCode;

/// The command every remedy this front end prints starts with.
const INVOCATION: &str = "runner_ps3";

fn main() -> ProcessExit {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    let mut json = false;
    let outcome = cli::parse(&args)
        .map_err(Box::<Failure>::from)
        .and_then(|command| {
            json = command.json;
            let context = Context::from_env(
                Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."),
                INVOCATION,
            );
            // The standalone runner serves scripts: --reclaim is the
            // operator's answer, and nothing prompts.
            verbs::execute_live(&command, &context, &mut |_| Ok(true))
        });
    match outcome {
        Ok(report) => match report.render(json) {
            Ok(lines) => {
                print(&lines);
                ProcessExit::from(ExitCode::Ok.code() as u8)
            }
            Err(error) => {
                eprintln!("{INVOCATION}: {error}");
                ProcessExit::from(error.exit_code().code() as u8)
            }
        },
        Err(failure) => {
            if let Some(Ok(lines)) = failure.report.as_ref().map(|r| r.render(json)) {
                print(&lines);
            }
            if let Some(lease) = &failure.lease {
                eprintln!("{INVOCATION}: lease: {lease}");
            }
            eprintln!("{INVOCATION}: {}", failure.error);
            if failure.error.exit_code() == ExitCode::Usage {
                eprintln!("{}", cli::USAGE);
            }
            ProcessExit::from(failure.error.exit_code().code() as u8)
        }
    }
}

fn print(lines: &[String]) {
    for line in lines {
        println!("{line}");
    }
}
