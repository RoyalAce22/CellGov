//! `cellgov` -- install a PS3 game, boot it through the
//! deterministic runtime, and diff the result.
//!
//! This crate builds the `cellgov` binary. `cli::reference`
//! renders the command tree of `cli::parse` in three ways:
//! - the examples that each command's help leads with;
//! - the committed `docs/cli/` pages;
//! - the `clap_complete` shell scripts.
//!
//! Thus a command that the binary accepts and a command that the
//! reference documents cannot differ.
//!
//! The crate is a thin shim. It keeps four concerns:
//! - presentation: report text, tables, JSON shaping, the progress bar,
//!   colour and generated markdown;
//! - process concerns: exit codes, the stdout/stderr split, signals,
//!   child processes, and the location of the VFS root and key vault
//!   from flags and the environment;
//! - argument shape;
//! - dispatch.
//!
//! A function lives in the library crate that owns its domain if it
//! can move there without any of these:
//! - an import of `clap`;
//! - printing;
//! - the end of the process;
//! - a name of the CLI's own error and exit types.
//!
//! The anchor-fixture layout and the title-page generator stay in the
//! CLI.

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

#[cfg(feature = "decrypt")]
mod caller_census;
mod cli;
mod composition;
mod disasm;
mod dump_prx_imports;
mod env_vars;
mod funcs;
mod game;
mod hypercall_census;
mod lv2_census;
mod lv2_discover;
#[cfg(feature = "decrypt")]
mod lv2_extract;
mod lv2_tables;
mod oracle_gap;
mod paths;
mod ppu_census;
mod progress;
mod repository_census;
mod spu_census;
mod spu_disasm;
mod title_images;

use std::path::Path;

use cli::confirm::Answers;
use cli::exit::{CommandError, CommandExitCode};
use cli::parse::{
    self, BootCommand, Cli, Command, DevCommand, DiffCommand, FirmwareCommand, Globals,
    KeysCommand, ScenarioCommand, SelfCommand, TitleCommand,
};
use cli::scenarios::{report, run_scenario, SCENARIOS};
use cli::store::read;

fn main() {
    let argv = collect_args_or_die();
    let Cli { globals, command } = parse::parse_or_exit(&argv);
    let code = match dispatch(&command, &globals) {
        Ok(code) => code,
        Err(error) => match cli::exit::report(error) {
            Some(code) => code,
            None => cellgov_terminal::interrupt::exit_interrupted(),
        },
    };
    std::process::exit(i32::from(code.value()));
}

fn dispatch(command: &Command, globals: &Globals) -> Result<CommandExitCode, CommandError> {
    let vfs_flag = globals.vfs_root.as_deref();
    let answers = Answers {
        yes: globals.yes,
        no_input: globals.no_input,
    };
    match command {
        Command::Status => {
            read::status(&read::store_root(vfs_flag)?, globals.format, globals.quiet)?;
            Ok(CommandExitCode::SUCCESS)
        }
        Command::Firmware(FirmwareCommand::List) => {
            read::firmware_list(&read::store_root(vfs_flag)?, globals.format)
        }
        Command::Firmware(FirmwareCommand::Show { version }) => {
            read::firmware_show(&read::store_root(vfs_flag)?, version, globals.format)
        }
        Command::Firmware(FirmwareCommand::Verify { version }) => {
            read::firmware_verify(&read::store_root(vfs_flag)?, version, globals.format)
        }
        Command::Firmware(FirmwareCommand::VerifyPups { pup_directory }) => {
            read::firmware_verify_pups(&read::store_root(vfs_flag)?, pup_directory, globals.format)
        }
        Command::Firmware(FirmwareCommand::Kernels) => {
            read::firmware_kernels(&read::store_root(vfs_flag)?, globals.format)
        }
        Command::Firmware(FirmwareCommand::Uninstall(args)) => {
            cli::store::uninstall::firmware(args, &read::store_root(vfs_flag)?, answers)
        }
        Command::Title(TitleCommand::List) => {
            read::title_list(&read::store_root(vfs_flag)?, globals.format)
        }
        Command::Title(TitleCommand::Show { title_id }) => {
            read::title_show(&read::store_root(vfs_flag)?, title_id, globals.format)
        }
        Command::Title(TitleCommand::Verify { title_id, ver }) => read::title_verify(
            &read::store_root(vfs_flag)?,
            title_id,
            ver.as_deref(),
            globals.format,
        ),
        Command::Firmware(FirmwareCommand::Install(args)) => {
            let store = store_root(&args.output, vfs_flag)?;
            cli::store::firmware::install(args, &store, globals.render(), globals.verbose)
        }
        Command::Title(TitleCommand::Install(args)) => {
            let store = store_root(&args.output, vfs_flag)?;
            cli::store::title::install(args, &store, globals.render())
        }
        Command::Title(TitleCommand::InstallUpdate(args)) => {
            let store = store_root(&args.output, vfs_flag)?;
            cli::store::title::install_update(args, &store, globals.render())
        }
        Command::Title(TitleCommand::Uninstall(args)) => {
            let store = store_root(&args.output, vfs_flag)?;
            cli::store::uninstall::title(args, &store, answers)
        }
        Command::Keys(keys) => {
            let output = match keys {
                KeysCommand::Show { output, .. } | KeysCommand::Remove { output } => output,
                KeysCommand::Import(args) => &args.output,
            };
            let store = store_root(output, vfs_flag)?;
            cli::store::keys_cmd::run(keys, &store)
        }
        Command::SelfCmd(SelfCommand::Decrypt(args)) => {
            let vfs_root = cli::title::resolve_ps3_vfs_root(vfs_flag)?;
            let store = cli::keys::install_root_of(&vfs_root);
            cli::store::self_decrypt::run(args, &vfs_root, &store)
        }
        Command::Boot(BootCommand::Run(args)) => {
            cli::boot_cmd::run_game(args, vfs_flag, globals.render())
        }
        Command::Boot(BootCommand::Bench(args)) => {
            cli::boot_cmd::bench_boot(args, vfs_flag, globals.render())
        }
        Command::Boot(BootCommand::BenchOnce(args)) => {
            cli::boot_cmd::bench_boot_once(args, vfs_flag, globals.render())
        }
        Command::Diff(DiffCommand::Compare(args)) => {
            cli::compare::run(args, globals.format, SCENARIOS)
        }
        Command::Diff(DiffCommand::Observations { a, b }) => {
            cli::compare::run_compare_observations(a, b, globals.format)
        }
        Command::Diff(DiffCommand::Diverge { a, b }) => cli::compare::run_diverge(a, b),
        Command::Diff(DiffCommand::Zoom { a, b, step, unit }) => {
            cli::compare::run_zoom(a, b, *step, *unit)
        }
        Command::Explore(args) => cli::explore::run(args, globals.format, SCENARIOS, vfs_flag),
        Command::Scenario(ScenarioCommand::List) => {
            for name in SCENARIOS {
                println!("{name}");
            }
            Ok(CommandExitCode::SUCCESS)
        }
        Command::Scenario(ScenarioCommand::Run { name }) => match run_scenario(name) {
            Some((label, result)) => {
                println!("{}", report(label, &result));
                Ok(CommandExitCode::SUCCESS)
            }
            None => Err(CommandError::failed(format!(
                "unknown scenario: {name}\navailable: {}",
                SCENARIOS.join(", ")
            ))),
        },
        Command::Scenario(ScenarioCommand::Dump { name }) => {
            cli::dump::run(name, SCENARIOS)?;
            Ok(CommandExitCode::SUCCESS)
        }
        Command::Ps3(ps3) => cli::ps3::run(ps3, globals.format, answers),
        Command::Dev(dev) => dispatch_dev(dev, vfs_flag, globals),
    }
}

fn dispatch_dev(
    dev: &DevCommand,
    vfs_flag: Option<&Path>,
    globals: &Globals,
) -> Result<CommandExitCode, CommandError> {
    match dev {
        DevCommand::Ref(command) => cli::ref_db::run(command, globals.format),
        DevCommand::Disasm(args) => disasm::run(args, vfs_flag),
        DevCommand::SpuDisasm(args) => spu_disasm::run(args, vfs_flag),
        DevCommand::SpuCensus(args) => spu_census::run(args, vfs_flag, globals.format),
        DevCommand::PpuCensus(args) => ppu_census::run(args, vfs_flag, globals.format),
        DevCommand::PpuCoverageGen(args) => cli::ppu_coverage_gen::run(args),
        DevCommand::PrxImports(args) => {
            dump_prx_imports::run(args, vfs_flag)?;
            Ok(CommandExitCode::SUCCESS)
        }
        DevCommand::Funcs(args) => {
            funcs::run(args, vfs_flag)?;
            Ok(CommandExitCode::SUCCESS)
        }
        DevCommand::Lv2Discover(args) => {
            lv2_discover::run(args, vfs_flag, globals.format)?;
            Ok(CommandExitCode::SUCCESS)
        }
        DevCommand::Lv2Census(args) => {
            lv2_census::run(args, vfs_flag)?;
            Ok(CommandExitCode::SUCCESS)
        }
        DevCommand::HypercallCensus(args) => {
            hypercall_census::run(args, vfs_flag)?;
            Ok(CommandExitCode::SUCCESS)
        }
        DevCommand::RepositoryCensus(args) => {
            repository_census::run(args, vfs_flag)?;
            Ok(CommandExitCode::SUCCESS)
        }
        #[cfg(feature = "decrypt")]
        DevCommand::Lv2Extract(args) => lv2_extract::run(args, vfs_flag, globals.format),
        #[cfg(feature = "decrypt")]
        DevCommand::CallerCensus(args) => caller_census::run(args, vfs_flag),
        DevCommand::Rpcs3Attribute(args) => {
            cli::rpcs3_attribute::run(args)?;
            Ok(CommandExitCode::SUCCESS)
        }
        DevCommand::FixtureGen(args) => cli::fixture_gen::run(args, vfs_flag),
        DevCommand::TitlesGen(args) => cli::titles_gen::run(args),
        DevCommand::CliGen(args) => {
            cli::cli_gen::run(args)?;
            Ok(CommandExitCode::SUCCESS)
        }
        DevCommand::WorkspaceGen(args) => {
            cli::workspace_gen::run(args)?;
            Ok(CommandExitCode::SUCCESS)
        }
        DevCommand::RelationsGen(args) => {
            cli::relations::generate(args)?;
            Ok(CommandExitCode::SUCCESS)
        }
        DevCommand::RelationsCheck(args) => cli::relations::check(args),
        DevCommand::Completions(args) => cli::cli_gen::completions(args),
        DevCommand::GenManifest(args) => cli::gen_manifest::run(args, vfs_flag),
        DevCommand::RecordAnchors(args) => cli::record_anchors::run(args, globals.render()),
        DevCommand::OracleGap => oracle_gap::run(vfs_flag),
        DevCommand::PpuTraceReplay(args) => cli::ppu_trace_replay::run(args, globals.format),
        DevCommand::Fuzz(args) => cli::fuzz::run_with_render(args, globals.render()),
    }
}

/// The store root a command writes under. Without `--output` it is
/// the directory enclosing the resolved PS3 VFS root, so one root flag
/// serves the whole binary.
///
/// # Errors
///
/// Returns an error if the command needs an empty VFS root override.
fn store_root(
    output: &parse::VfsOutput,
    vfs_flag: Option<&Path>,
) -> Result<std::path::PathBuf, CommandError> {
    Ok(match &output.output {
        Some(dir) => dir.clone(),
        None => cli::store::read::store_root(vfs_flag)?,
    })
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

#[cfg(test)]
#[path = "tests/census_support.rs"]
mod census_support;
