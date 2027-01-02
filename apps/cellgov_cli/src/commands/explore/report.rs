//! The report that the scenario and the micro-test forms share.

use cellgov_explore::ExplorationResult;

use crate::cli::exit::CommandExitCode;
use crate::cli::parse::OutputFormat;
use crate::cli::run_warnings::{report_first_invariant_break, report_first_mfc_exception};

/// Print an exploration of the `label` target `name` and give its exit:
/// a schedule-sensitive outcome fails.
pub(super) fn report_exploration(
    label: &str,
    name: &str,
    result: Option<ExplorationResult>,
    format: OutputFormat,
) -> CommandExitCode {
    let Some(r) = result else {
        println!("{label}: {name}");
        println!("outcome: no branching points (single-unit or trivial)");
        return CommandExitCode::SUCCESS;
    };
    report_first_invariant_break(r.first_invariant_break.as_ref());
    report_first_mfc_exception(r.first_mfc_exception.as_deref());
    match format {
        OutputFormat::Human => {
            println!("{label}: {name}");
            print!("{}", cellgov_explore::report::format_human(&r));
        }
        OutputFormat::Json => {
            println!("{}", cellgov_explore::report::format_json(&r));
        }
    }
    CommandExitCode::new(
        if r.outcome == cellgov_explore::OutcomeClass::ScheduleSensitive {
            crate::cli::exit_codes::FAILED
        } else {
            0
        },
    )
}
