//! Builds the `cellgov` command line for PS3 title installation, boot, and comparison.
//! The command tree in `commands` supplies command help, the CLI reference, and
//! shell completions.
//!
//! The crate is a thin shim over the library crates. It keeps:
//!
//! - presentation: report text, JSON shaping, progress and generated markdown
//! - process concerns: exit codes, output streams, signals, child processes, and the
//!   location of the VFS root and the key vault
//! - argument shape and dispatch
//! - the anchor-fixture layout and the title-page generator
//!
//! `commands` mirrors what the operator types: one directory for each noun and one file or
//! directory for each verb. To add a verb:
//!
//! - Write its file. It holds the arguments, the examples, the global flags that the verb
//!   reads, and `run`. The verb has its own arguments type, so a route to another verb's
//!   `run` does not compile.
//! - Add it to the lists in the `mod.rs` of its noun.
//! - Regenerate `docs/cli/` with `cellgov dev cli-gen`.
//!
//! Code that is not a command stays outside `commands`.
//!
//! If any other function needs none of these, put it in the library crate that owns its
//! domain:
//!
//! - `clap`
//! - printing
//! - ending the process
//! - the CLI's own error and exit types

#![allow(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "CLI binary: stdout/stderr are the user-facing output channel"
)]
#![deny(clippy::expect_used, clippy::panic, clippy::unreachable)]
#![cfg_attr(
    test,
    allow(
        clippy::expect_used,
        clippy::panic,
        clippy::unreachable,
        clippy::unwrap_used
    )
)]

// First, so that its `println!` and `eprintln!` are the ones of each module.
#[macro_use]
mod boot_log;
mod cli;
mod commands;
mod composition;
mod env_vars;
mod game;
mod guest_output;
mod lv2_tables;
mod paths;
mod progress;
mod title_images;

use cli::parse::{self, Cli};

fn main() {
    let _log = boot_log::CloseOnPanic::new();
    let argv = collect_args_or_die();
    let Cli { globals, command } = parse::parse_or_exit(&argv);
    let (code, failed) = match commands::run(&command, &globals) {
        Ok(code) => (code, false),
        Err(error) => match cli::exit::report(error) {
            Some(code) => (code, true),
            None => cellgov_terminal::interrupt::exit_interrupted(),
        },
    };
    // The exit runs no destructor.
    boot_log::close(code.value(), failed);
    std::process::exit(i32::from(code.value()));
}

/// Materialize argv as `Vec<String>`, dying with a structured error
/// where `std::env::args` would panic on a non-UTF-8 argument.
fn collect_args_or_die() -> Vec<String> {
    let mut out = Vec::new();
    for (i, raw) in std::env::args_os().enumerate() {
        match raw.into_string() {
            Ok(s) => out.push(s),
            Err(os) => parse::die_usage(&format!(
                "argv[{i}]: not valid UTF-8 ({os:?}); cellgov accepts only UTF-8 arguments"
            )),
        }
    }
    out
}

#[cfg(test)]
#[path = "tests/main_tests.rs"]
mod tests;
