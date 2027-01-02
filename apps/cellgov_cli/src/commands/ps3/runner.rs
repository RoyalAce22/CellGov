//! How each verb of `cellgov ps3` drives the PS3 runner's library.
//!
//! This module runs the runner's command, prints the report that the library
//! returns, and maps the runner's failure classes onto `cellgov`'s exit
//! contract. Every verb's behaviour lives in `runner_ps3::verbs`.

use std::path::Path;

use cellgov_compare::console_profile::ConsoleProfileError;
use runner_ps3::cli::Command as RunnerCommand;
use runner_ps3::console::ConsoleError;
use runner_ps3::lease::LeaseError;
use runner_ps3::ledger::LedgerError;
use runner_ps3::load::LoadError;
use runner_ps3::queue::QueueError;
use runner_ps3::run::Reclaim;
use runner_ps3::verbs::{self, Context, Report};
use runner_ps3::RunnerPs3Error;

use crate::boot_log::mask_of_process;
use crate::cli::confirm::{self, Answers};
use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::exit_codes;
use crate::cli::parse::{Globals, OutputFormat};

const INVOCATION: &str = "cellgov ps3";

/// The statuses the runner's failures map to beyond the shared 0-5
/// contract.
pub(super) const EXIT_CODES: &str = "Exit codes particular to this command:
  50  refused before changing the console: a lease, a stale result, a profile
      the console fails, an occupied game directory, an existing capture, a
      hot console, a full /dev_hdd0, a probe whose PPU code holds a UART or gamepad call number,
      a run or fetch of a test that is not the deployed one,
      a wait in the console queue that ran out, a peek of a range the crash ledger lists,
      an lv1 peek not wholly below the recorded end of lv1 RAM, or, while no capture
      records that end, an lv1 peek of a page no committed lv1 capture names
  51  the console did not answer as the protocol requires, or is down
  52  the test left no result within the manifest's budget
  53  the fetched bytes are not one whole CGOV frame
  54  the capture succeeded, but cleanup left something on the console";

/// The runner refused before changing the console.
const EXIT_REFUSED: i32 = exit_codes::command_specific(50);
/// The console did not answer as the protocol requires.
const EXIT_TRANSPORT: i32 = exit_codes::command_specific(51);
/// The test left no result within the manifest's budget.
const EXIT_TIMEOUT: i32 = exit_codes::command_specific(52);
/// The fetched bytes are not one whole CGOV frame.
const EXIT_FRAME: i32 = exit_codes::command_specific(53);
/// Cleanup after a capture left something on the console.
const EXIT_CLEANUP: i32 = exit_codes::command_specific(54);

/// The arguments of a verb that the runner has too.
pub(super) trait RunnerVerb {
    /// Writes the verb and each of its flags except `--json` into `out`.
    fn set(&self, out: &mut RunnerCommand);
}

fn runner_command(args: &impl RunnerVerb, json: bool) -> RunnerCommand {
    let mut out = RunnerCommand {
        json,
        ..RunnerCommand::default()
    };
    args.set(&mut out);
    out
}

/// Runs the runner's command and prints its report in the selected format.
///
/// To clear an occupied game directory with `--reclaim`, approve the confirmation.
/// If the run cannot prompt, pass `--yes` to approve it.
///
/// # Errors
///
/// The runner's failure, with its status from [`exit_code`].
pub(super) fn execute(
    args: &impl RunnerVerb,
    globals: &Globals,
) -> Result<CommandExitCode, CommandError> {
    let json = globals.format == OutputFormat::Json;
    let context = Context::from_env(crate::paths::workspace_root(), INVOCATION);
    let outcome = verbs::execute_live(
        &runner_command(args, json),
        &context,
        &mut may_reclaim(globals.answers()),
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
/// In JSON, `out` does not hold an absolute path of the host:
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
        let mask = mask_of_process(Path::new(""));
        *out = mask.host_path(&below.display().to_string()).into();
    }
    report.render(json)
}

const WITHOUT_RECLAIM: &str = "rerun without --reclaim to leave the directory";

fn reclaim_question(reclaim: &Reclaim) -> String {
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

fn may_reclaim(answers: Answers) -> impl FnMut(&Reclaim) -> Result<bool, RunnerPs3Error> {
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

/// Maps runner failures to CLI exit codes. Runner-specific failures use codes 50 through 54.
fn exit_code(error: &RunnerPs3Error) -> i32 {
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
#[path = "tests/runner_tests.rs"]
mod tests;
