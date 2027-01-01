//! `cellgov ps3`: the PS3 runner's verbs, driven through its library.
//!
//! This module maps the clap arguments onto the runner's command,
//! prints the report the library returns, and maps the runner's failure
//! classes onto `cellgov`'s exit contract. Every verb's behaviour lives
//! in `runner_ps3::verbs`.

use std::path::Path;

use cellgov_compare::console_profile::ConsoleProfileError;
use runner_ps3::cli::{Command as RunnerCommand, Verb};
use runner_ps3::console::ConsoleError;
use runner_ps3::lease::LeaseError;
use runner_ps3::ledger::LedgerError;
use runner_ps3::load::LoadError;
use runner_ps3::queue::QueueError;
use runner_ps3::run::Reclaim;
use runner_ps3::verbs::{self, Context, Report};
use runner_ps3::RunnerPs3Error;

use crate::boot_log::mask_of_process;

use super::confirm::{self, Answers};
use super::exit::{CommandError, CommandExitCode};
use super::exit_codes;
use super::parse::{OutputFormat, Ps3Command, Ps3Debugger, Ps3Identity, Ps3ManifestArgs};

pub(crate) const INVOCATION: &str = "cellgov ps3";

/// The runner refused before changing the console.
pub(crate) const EXIT_REFUSED: i32 = exit_codes::command_specific(50);
/// The console did not answer as the protocol requires.
pub(crate) const EXIT_TRANSPORT: i32 = exit_codes::command_specific(51);
/// The test left no result within the manifest's budget.
pub(crate) const EXIT_TIMEOUT: i32 = exit_codes::command_specific(52);
/// The fetched bytes are not one whole CGOV frame.
pub(crate) const EXIT_FRAME: i32 = exit_codes::command_specific(53);
/// Cleanup after a capture left something on the console.
pub(crate) const EXIT_CLEANUP: i32 = exit_codes::command_specific(54);

/// Runs the console command and prints its report in the selected format.
/// To clear an occupied game directory with `--reclaim`, approve the confirmation.
/// If the run cannot prompt, pass `--yes` to approve it.
///
/// # Errors
///
/// The runner's failure, with its status from [`exit_code`].
pub(crate) fn run(
    command: &Ps3Command,
    format: OutputFormat,
    answers: Answers,
) -> Result<CommandExitCode, CommandError> {
    let json = format == OutputFormat::Json;
    let context = Context::from_env(crate::paths::workspace_root(), INVOCATION);
    let outcome = verbs::execute_live(
        &runner_command(command, json),
        &context,
        &mut may_reclaim(answers),
    );
    match outcome {
        Ok(report) => {
            let lines = lines_of(report, &context.workspace_root, json)
                .map_err(|error| CommandError::status(exit_code(&error), error.to_string()))?;
            print(&lines);
            Ok(CommandExitCode::SUCCESS)
        }
        Err(failure) => {
            let report = failure.report;
            if let Some(Ok(lines)) = report.map(|r| lines_of(r, &context.workspace_root, json)) {
                print(&lines);
            }
            if let Some(lease) = &failure.lease {
                eprintln!("{INVOCATION}: lease: {lease}");
            }
            Err(CommandError::status(
                exit_code(&failure.error),
                format!("{INVOCATION}: {}", failure.error),
            ))
        }
    }
}

/// The lines of `report` as the command prints them.
///
/// In JSON, `out` is no absolute path of the host:
///
/// - A path at or below `checkout` becomes relative to `checkout`.
/// - [`cellgov_log::Mask::host_path`] masks each other path.
///
/// The JSON keeps the reason of a recapture as the operator gave it.
///
/// # Errors
///
/// Returns an error if the JSON form does not serialize.
fn lines_of(
    mut report: Report,
    checkout: &Path,
    json: bool,
) -> Result<Vec<String>, RunnerPs3Error> {
    let out = match &mut report {
        Report::Console { capture, .. } => capture.as_mut().map(|capture| &mut capture.out),
        Report::Peek { out, .. } => out.as_mut(),
        Report::Unlock { .. } | Report::Convert { .. } | Report::Status(_) => None,
    };
    if let Some(out) = out.filter(|_| json) {
        let below = match out.strip_prefix(checkout) {
            Ok(below) if below.as_os_str().is_empty() => Path::new("."),
            Ok(below) => below,
            Err(_) => out,
        };
        // These verbs read no store, so no directory gets the mark `<vfs>`.
        let mask = mask_of_process(Path::new(""), &[]);
        *out = mask.host_path(&below.display().to_string()).into();
    }
    report.render(json)
}

const WITHOUT_RECLAIM: &str = "rerun without --reclaim to leave the directory";

pub(crate) fn reclaim_question(reclaim: &Reclaim) -> String {
    let mut question = format!(
        "--reclaim empties {} on the console, removing:",
        reclaim.game_dir
    );
    for path in &reclaim.contents {
        question.push_str(
            "
  ",
        );
        question.push_str(path);
    }
    question.push_str(
        "
empty it?",
    );
    question
}

pub(crate) fn may_reclaim(
    answers: Answers,
) -> impl FnMut(&Reclaim) -> Result<bool, RunnerPs3Error> {
    move |reclaim| {
        confirm::decide(&reclaim_question(reclaim), answers, WITHOUT_RECLAIM)
            .map_err(|cannot| RunnerPs3Error::Usage(cannot.to_string()))
    }
}

fn print(lines: &[String]) {
    for line in lines {
        println!("{line}");
    }
}

pub(crate) fn runner_command(command: &Ps3Command, json: bool) -> RunnerCommand {
    let mut out = RunnerCommand {
        json,
        ..RunnerCommand::default()
    };
    match command {
        Ps3Command::Status(identity) => {
            out.verb = Some(Verb::Status);
            set_identity(&mut out, identity);
        }
        Ps3Command::Deploy(args) => {
            out.verb = Some(Verb::Deploy);
            set_target(&mut out, &args.target);
            out.reclaim = args.reclaim;
            out.wait_cool = args.wait_cool;
        }
        Ps3Command::Run(args) => {
            out.verb = Some(Verb::Run);
            set_target(&mut out, &args.target);
            out.poll_ms = args.poll_ms;
            out.wait_cool = args.wait_cool;
        }
        Ps3Command::Fetch(args) => {
            out.verb = Some(Verb::Fetch);
            set_target(&mut out, &args.target);
            out.out = Some(args.out.clone());
            out.wait_cool = args.wait_cool;
        }
        Ps3Command::Cleanup(args) => {
            out.verb = Some(Verb::Cleanup);
            set_target(&mut out, args);
        }
        Ps3Command::Capture(args) => {
            out.verb = Some(Verb::Capture);
            set_target(&mut out, &args.target);
            out.harness_revision = Some(args.harness_revision.clone());
            out.out = args.out.clone();
            out.poll_ms = args.poll_ms;
            out.reclaim = args.reclaim;
            out.keep_deployed = args.keep_deployed;
            out.recapture = args.recapture;
            out.reason = args.reason.clone();
            out.wait_cool = args.wait_cool;
        }
        Ps3Command::Convert(args) => {
            out.verb = Some(Verb::Convert);
            out.frame = Some(args.frame.clone());
            out.manifest = Some(args.manifest.clone());
            out.profile = args.profile.clone();
            out.profiles = args.profiles.clone();
            out.out = args.out.clone();
        }
        Ps3Command::Unlock(args) => {
            out.verb = Some(Verb::Unlock);
            out.host = args.host.clone();
        }
        Ps3Command::Peek(args) => {
            out.verb = Some(Verb::Peek);
            out.host = args.host.clone();
            out.space = Some(args.space);
            out.width = Some(args.width);
            out.addresses = Some(args.address.clone());
            out.reads = args.reads;
            out.out = args.out.clone();
        }
    }
    out
}

fn set_identity(out: &mut RunnerCommand, identity: &Ps3Identity) {
    out.host = identity.host.clone();
    out.profile = identity.profile.clone();
    out.profiles = identity.profiles.clone();
    out.model = identity.model.clone();
    out.cfw = identity.cfw.clone();
    out.debugger = identity.debugger.map(|d| d == Ps3Debugger::Attached);
}

fn set_target(out: &mut RunnerCommand, target: &Ps3ManifestArgs) {
    set_identity(out, &target.identity);
    out.manifest.clone_from(&target.manifest);
    out.case.clone_from(&target.case);
}

/// Maps runner failures to CLI exit codes. Runner-specific failures use codes 50 through 54.
pub(crate) fn exit_code(error: &RunnerPs3Error) -> i32 {
    match error {
        RunnerPs3Error::Usage(_)
        | RunnerPs3Error::Console(ConsoleError::OperatorMissing { .. }) => exit_codes::USAGE,
        RunnerPs3Error::LocalRead { .. }
        | RunnerPs3Error::NoSharedInputs { .. }
        | RunnerPs3Error::Manifest(_)
        | RunnerPs3Error::Suite(_)
        | RunnerPs3Error::Capture(_)
        | RunnerPs3Error::Profile(
            ConsoleProfileError::Io { .. }
            | ConsoleProfileError::Parse(_)
            | ConsoleProfileError::UnknownReference(_)
            | ConsoleProfileError::NoModels(_)
            | ConsoleProfileError::LoadLimits(_),
        )
        | RunnerPs3Error::LocalWrite { .. }
        | RunnerPs3Error::HostClock
        | RunnerPs3Error::Serialize(_)
        | RunnerPs3Error::Queue(QueueError::Io { .. } | QueueError::GuardBusy { .. })
        | RunnerPs3Error::Ledger(
            LedgerError::Io { .. }
            | LedgerError::Malformed { .. }
            | LedgerError::Suite(_)
            | LedgerError::UndeclaredSpace { .. }
            | LedgerError::Disagree { .. },
        ) => exit_codes::FAILED,
        RunnerPs3Error::Queue(QueueError::Timeout { .. })
        | RunnerPs3Error::Ledger(
            LedgerError::Listed { .. }
            | LedgerError::NoLv1Bound { .. }
            | LedgerError::OutsideLv1Ram { .. },
        ) => EXIT_REFUSED,
        RunnerPs3Error::Queue(QueueError::ConsoleDown { .. }) | RunnerPs3Error::Peek(_) => {
            EXIT_TRANSPORT
        }
        RunnerPs3Error::Refused { .. }
        | RunnerPs3Error::PassiveOnlySyscall { .. }
        | RunnerPs3Error::UnscannableElf { .. }
        | RunnerPs3Error::SelfWithoutElf { .. }
        | RunnerPs3Error::TestNotDeployed { .. }
        | RunnerPs3Error::Lease(LeaseError::Held { .. })
        | RunnerPs3Error::Console(ConsoleError::Contradiction { .. })
        | RunnerPs3Error::Profile(
            ConsoleProfileError::Mismatch { .. } | ConsoleProfileError::UnknownProfile { .. },
        )
        | RunnerPs3Error::Load(
            LoadError::Hot { .. } | LoadError::StillHot { .. } | LoadError::Full { .. },
        ) => EXIT_REFUSED,
        RunnerPs3Error::Transport(_)
        | RunnerPs3Error::Lease(LeaseError::Transport(_))
        | RunnerPs3Error::Console(ConsoleError::PageMissing { .. })
        | RunnerPs3Error::Load(LoadError::Unstated(_)) => EXIT_TRANSPORT,
        RunnerPs3Error::Timeout { .. }
        | RunnerPs3Error::StillRunning { .. }
        | RunnerPs3Error::NotStarted { .. } => EXIT_TIMEOUT,
        RunnerPs3Error::Frame(_) => EXIT_FRAME,
        RunnerPs3Error::Cleanup { .. } => EXIT_CLEANUP,
    }
}

#[cfg(test)]
#[path = "tests/ps3_tests.rs"]
mod tests;
