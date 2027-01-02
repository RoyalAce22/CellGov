//! Uses one composed boot to explore schedules over a window.
//! [`cellgov_explore::explore_window`] restores a snapshot for each alternate.

use std::rc::Rc;

use cellgov_boot::manifest::CheckpointTrigger;
use cellgov_boot::prepare::{
    prepare, BootServices, DiagnosticOptions, ExecutionOptions, PrepareOptions, PreparedBoot,
    TitleOptions,
};
use cellgov_boot::step_loop::{rsx_checkpoint_addr, rsx_reserved_write};
use cellgov_compare::BootOverrides;
use cellgov_core::Runtime;
use cellgov_explore::{
    open_window, ExplorationConfig, ExplorationResult, OutcomeClass, StopClass, StopReason,
    WindowStart,
};

use super::window::{never_opened, start_past_cap};
use crate::boot_log::show_recent_calls;
use crate::cli::boot_cmd::{anchor_plan, firmware_module_dir, plan_max_steps, resolve_boot_inputs};
use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::exit_codes;
use crate::cli::parse::{value, Globals, GlobalsRead, OutputFormat, Reads, ReadsGlobals};
use crate::cli::reference::Examples;
use crate::cli::run_warnings::{report_first_invariant_break, report_first_mfc_exception};
use crate::cli::title::resolve_ps3_vfs_root;
use crate::commands::boot::{BootSelection, TitleSelector};
use crate::game::StderrSink;
use crate::guest_output::GuestOutput;
use cellgov_boot::compose::ResolvedPlan;

const SUBCMD: &str = "explore title";

/// The two window-start flags are mutually exclusive.
const WINDOW_START_GROUP: &str = "window_start";

/// The outcomes `explore title` has beyond the shared 0-5 contract.
const EXIT_CODES: &str = "Exit codes particular to this command:
  20  the model refused a schedule it was asked to explore: a refused
      commit, or a refused step. The cell's own first-rsx-write
      checkpoint is not one of them.
  21  the window never opened: the boot reached a terminal state, a
      cap, a refusal or a fault before the start condition
  22  a schedule the exploration ran ended in a guest fault. Distinct
      from 20: the guest's own step failed rather than the model
      declining one. A refusal outranks it.
  23  the window holds a spawn whose staged init pass no exploration
      runs, so the search answers for none of it. Nothing is wrong with
      the model; start the window after the spawn or end it before.

A schedule-sensitive window -- two schedules that both ran themselves
out committed different memory -- takes the shared status 1. A cap the
caller set, and a window whose units all blocked, report inconclusive
and exit 0.";

pub(crate) const EXAMPLES: Examples = Examples {
    path: "explore title",
    lines: &[
        "cellgov explore title --title flow --fw 1.50",
        "cellgov explore title --title sshd --fw 4.93 --start-step 20000",
        "cellgov explore title --title wipeout --fw 4.93 --max-schedules 32 --format json",
    ],
};

/// `cellgov explore title`
#[derive(Debug, clap::Args)]
#[command(after_help = EXIT_CODES)]
pub(crate) struct TitleArgs {
    #[command(flatten)]
    pub selector: TitleSelector,
    #[command(flatten)]
    pub selection: BootSelection,
    /// Retired-instruction cap for the whole boot, the window
    /// included; defaults to the cap the cell's anchor was recorded at.
    #[arg(long, value_name = "N")]
    pub max_steps: Option<usize>,
    /// Explore at most this many alternate schedules.
    #[arg(long, value_name = "N", default_value_t = cellgov_explore::config::DEFAULT_MAX_SCHEDULES)]
    pub max_schedules: usize,
    /// Take at most this many runtime steps per replayed schedule.
    #[arg(long, value_name = "N", default_value_t = cellgov_explore::config::DEFAULT_MAX_STEPS_PER_RUN)]
    pub max_steps_per_run: usize,
    /// Open the window after this many runtime steps.
    /// Without it and without --start-pc, the window opens at the
    /// first step two units are runnable at.
    #[arg(long, value_name = "N", group = WINDOW_START_GROUP)]
    pub start_step: Option<usize>,
    /// Open the window once a step yields at this guest PC. A PC
    /// reached inside a batch never matches.
    #[arg(long, value_name = "HEX", value_parser = value::hex_u64, group = WINDOW_START_GROUP)]
    pub start_pc: Option<u64>,
}

impl ReadsGlobals for TitleArgs {
    fn globals_read(&self) -> GlobalsRead {
        GlobalsRead {
            vfs_root: Reads::Yes,
            format: Reads::Yes,
            quiet: Reads::No,
            verbose: Reads::No,
            force_ansi: Reads::No,
        }
    }
}

/// Exit code: the model refused a schedule the exploration asked for.
const EXIT_MODEL_REFUSAL: i32 = exit_codes::command_specific(20);

/// Exit code: the boot ended before the window's start condition held.
const EXIT_WINDOW_NEVER_OPENED: i32 = exit_codes::command_specific(21);

/// Exit code: a schedule the exploration ran ended in a guest fault.
const EXIT_GUEST_FAULT: i32 = exit_codes::command_specific(22);

/// Exit code: the window holds something the search cannot reason
/// about, so it answers for none of it.
const EXIT_WINDOW_UNSERVED: i32 = exit_codes::command_specific(23);

/// Exit code: the window is schedule-sensitive, the same verdict the
/// scenario and microtest entry points give.
const EXIT_SCHEDULE_SENSITIVE: i32 = exit_codes::FAILED;

pub(crate) fn run(args: &TitleArgs, globals: &Globals) -> Result<CommandExitCode, CommandError> {
    let start = window_start(args);
    let vfs_root = resolve_ps3_vfs_root(globals.vfs_root.as_deref())?;
    let inputs = resolve_boot_inputs(
        &args.selector,
        &args.selection,
        BootOverrides::default(),
        &vfs_root,
        None,
        SUBCMD,
    )?;
    let firmware_dir = firmware_module_dir(&inputs.composition)?;
    let plan = ResolvedPlan::resolve(&inputs.title, &inputs.composition);
    // Without a cap of its own the exploration takes the cell's, so a
    // window opens over the same prefix the anchor covers.
    let max_steps = match args.max_steps {
        Some(max_steps) => max_steps,
        None => plan_max_steps(&plan, &inputs.title)?,
    };
    let checkpoint = anchor_plan(&plan).checkpoint;
    let mut rt = prepared_runtime(&inputs, firmware_dir.as_deref(), max_steps)?;
    // Both counts are runtime steps; see the doc on `WindowStart::Step`.
    if let Some(refusal) = start_past_cap(start, rt.max_steps()) {
        return Err(CommandError::status(exit_codes::USAGE, refusal));
    }

    let opened_at = match open_window(&mut rt, start) {
        Ok(step) => step,
        Err(error) => {
            return Err(CommandError::status(
                EXIT_WINDOW_NEVER_OPENED,
                never_opened(&error, checkpoint),
            ))
        }
    };

    let config = ExplorationConfig {
        max_schedules: args.max_schedules,
        max_steps_per_run: args.max_steps_per_run,
    };
    let result = cellgov_explore::explore_window(move || rt, &config);

    report_first_invariant_break(result.first_invariant_break.as_ref());
    report_first_mfc_exception(result.first_mfc_exception.as_deref());
    let window = Window {
        title: inputs.title.name().to_string(),
        start,
        opened_at,
        checkpoint,
    };
    match globals.format {
        OutputFormat::Human => print!("{}", human(&window, &result)),
        OutputFormat::Json => println!("{}", json(&window, &result)?),
    }
    Ok(CommandExitCode::new(exit_code(&window, &result)))
}

fn window_start(args: &TitleArgs) -> WindowStart {
    match (args.start_step, args.start_pc) {
        (Some(n), _) => WindowStart::Step(n),
        (_, Some(pc)) => WindowStart::Pc(pc),
        (None, None) => WindowStart::FirstBranchingPoint,
    }
}

/// Bring the title to a runtime one `step()` from its first instruction.
///
/// No staged child-init pass runs here or in the explorer's replays;
/// [`open_window`] refuses the first one it meets.
fn prepared_runtime(
    inputs: &crate::cli::boot_cmd::BootInputs,
    firmware_dir: Option<&str>,
    max_steps: usize,
) -> Result<Runtime, CommandError> {
    let prepared: PreparedBoot = prepare(PrepareOptions {
        title: TitleOptions {
            manifest: &inputs.title,
            elf_path: &inputs.elf_path,
            elf_data: inputs.elf_data.clone(),
            authority_id: inputs.authority_id,
            control_flags1: inputs.control_flags1,
            firmware_dir,
            composed_mounts: &inputs.composition.mounts,
            eboot_dirs: &inputs.composition.eboot_dirs,
            identity: &inputs.composition.identity,
        },
        execution: ExecutionOptions {
            runtime_max_steps: max_steps,
            budget_override: None,
            strict_reserved: false,
            capture_state_trace: false,
            guest_args: &[],
            patch_bytes: &[],
            engine: Default::default(),
        },
        diagnostics: DiagnosticOptions {
            print_banner: true,
            prescan: false,
            profile_pairs: false,
            dump_at_pc: None,
            dump_skip: 0,
            dump_mem_boot_addrs: &[],
            dump_mem_fault_ranges: &[],
        },
        services: BootServices {
            // `--format json` leaves one document on stdout.
            sink: Rc::new(StderrSink {
                guest: GuestOutput::shown(),
            }),
            keys: Rc::new(crate::cli::keys::ProcessKeyVault),
            taps: Rc::new(cellgov_boot::NoTaps),
        },
    })
    .inspect_err(|_| show_recent_calls())
    .map_err(|error| CommandError::failed(format!("{SUBCMD}: {error}")))?;
    Ok(prepared.rt)
}

/// Which part of the boot a verdict covers.
struct Window {
    title: String,
    start: WindowStart,
    /// Runtime-step count the window opened at.
    opened_at: usize,
    /// Where the cell's anchor stops the boot.
    checkpoint: CheckpointTrigger,
}

impl Window {
    /// Returns the window's final runtime-step count.
    /// A refused final commit or store adds one step to the baseline commit count.
    fn closed_at(&self, result: &ExplorationResult) -> usize {
        let uncommitted = usize::from(matches!(
            result.baseline_stop,
            StopReason::CommitError(_) | StopReason::ReservedStore { .. }
        ));
        self.opened_at
            .saturating_add(result.baseline_steps)
            .saturating_add(uncommitted)
    }

    /// The guest address `stop` is the cell's checkpoint at, or `None`
    /// when it is some other stop.
    ///
    /// A `first-rsx-write` checkpoint reaches this driver as a refused
    /// store or commit, so only the cell's trigger separates it from a
    /// refusal.
    fn checkpoint_addr(&self, stop: StopReason) -> Option<u64> {
        match stop {
            StopReason::CommitError(e) => rsx_checkpoint_addr(self.checkpoint, e),
            StopReason::ReservedStore { addr, region } => {
                rsx_reserved_write(self.checkpoint, addr, region)
            }
            _ => None,
        }
    }

    /// Whether `stop` is a refusal the cell's checkpoint does not
    /// explain.
    fn is_model_refusal(&self, stop: StopReason) -> bool {
        stop.class() == StopClass::Refusal && self.checkpoint_addr(stop).is_none()
    }

    /// How many refusals in `result` the cell's checkpoint does not
    /// explain, the baseline included.
    fn model_refusals(&self, result: &ExplorationResult) -> usize {
        self.count_stops(result, |stop| self.is_model_refusal(stop))
    }

    /// How many schedules in `result` the search would not answer for,
    /// the baseline included.
    fn unserved(&self, result: &ExplorationResult) -> usize {
        self.count_stops(result, |stop| stop.class() == StopClass::Unserved)
    }

    /// How many schedules in `result` ended in a guest fault, the
    /// baseline included.
    fn guest_faults(&self, result: &ExplorationResult) -> usize {
        self.count_stops(result, |stop| stop.class() == StopClass::Fault)
    }

    fn count_stops(
        &self,
        result: &ExplorationResult,
        mut names: impl FnMut(StopReason) -> bool,
    ) -> usize {
        result.stops().filter(|stop| names(*stop)).count()
    }
}

/// The status the run exits with.
///
/// A refusal, a fault or an unserved schedule outranks the verdict, in
/// that order: a schedule that stopped short leaves the classification
/// incomplete. A bound and the cell's checkpoint both exit clean.
fn exit_code(window: &Window, result: &ExplorationResult) -> i32 {
    if window.model_refusals(result) > 0 {
        return EXIT_MODEL_REFUSAL;
    }
    if window.guest_faults(result) > 0 {
        return EXIT_GUEST_FAULT;
    }
    if window.unserved(result) > 0 {
        return EXIT_WINDOW_UNSERVED;
    }
    match result.outcome {
        OutcomeClass::ScheduleSensitive => EXIT_SCHEDULE_SENSITIVE,
        OutcomeClass::ScheduleStable | OutcomeClass::Inconclusive => 0,
    }
}

fn window_lines(window: &Window, result: &ExplorationResult) -> String {
    // A step-count start already names the step it opened at.
    let at = match window.start {
        WindowStart::Step(_) => String::new(),
        _ => format!(" (step {})", window.opened_at),
    };
    let mut out = format!(
        "title: {}\nwindow_start: {}{at}\nwindow: steps {}..{}\n",
        window.title,
        window.start,
        window.opened_at,
        window.closed_at(result),
    );
    if let Some(addr) = window.checkpoint_addr(result.baseline_stop) {
        out.push_str(&format!(
            "window_end: the cell's {} checkpoint, at 0x{addr:08x}; the commit refusal \
             below is how the boot reaches it\n",
            window.checkpoint.as_cli_str(),
        ));
    }
    // An alternate stops at `--max-steps-per-run`, which can fall short
    // of the window. A truncated baseline already reports that through
    // its own `baseline_stop` line.
    if !result.baseline_stop.is_truncated() && result.schedules_truncated > 0 {
        out.push_str(&format!(
            "window_covered: {} of {} alternate(s) stopped before the window closed; each \
             stop is named below\n",
            result.schedules_truncated,
            result.schedules.len(),
        ));
    }
    out.push_str(&format!(
        "model_refusals: {}\n",
        window.model_refusals(result)
    ));
    // The shared exploration report omits guest faults.
    out.push_str(&format!("guest_faults: {}\n", window.guest_faults(result)));
    let unserved = window.unserved(result);
    out.push_str(&format!("unserved: {unserved}\n"));
    if unserved > 0 {
        out.push_str(
            "the window holds a spawn whose staged init pass no exploration runs, \
             so the search answers for none of it; start the window after the spawn \
             or end it before\n",
        );
    }
    out
}

fn human(window: &Window, result: &ExplorationResult) -> String {
    let mut out = window_lines(window, result);
    out.push_str(&cellgov_explore::report::format_human(result));
    if result.total_branching_points == 0 {
        out.push_str(
            "note: no step in the window had a second runnable unit, so the window has \
             one schedule\n",
        );
    }
    out
}

fn json(window: &Window, result: &ExplorationResult) -> Result<String, CommandError> {
    let exploration: serde_json::Value =
        serde_json::from_str(&cellgov_explore::report::format_json(result)).map_err(|error| {
            CommandError::failed(format!("explore title: decode JSON: {error}"))
        })?;
    let doc = serde_json::json!({
        "title": window.title,
        "window": {
            "start": window.start.to_string(),
            "opened_at": window.opened_at,
            "closed_at": window.closed_at(result),
            "ended_at_checkpoint": window
                .checkpoint_addr(result.baseline_stop)
                .map(|addr| format!("0x{addr:08x}")),
        },
        "model_refusals": window.model_refusals(result),
        "guest_faults": window.guest_faults(result),
        "unserved": window.unserved(result),
        "exploration": exploration,
    });
    serde_json::to_string_pretty(&doc)
        .map_err(|error| CommandError::failed(format!("explore title: encode JSON: {error}")))
}

#[cfg(test)]
#[path = "tests/title_tests.rs"]
mod tests;
