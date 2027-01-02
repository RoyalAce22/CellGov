//! One bench measurement of a composed title, for `boot bench` and
//! `boot bench-once`.

use std::path::Path;

use cellgov_boot::compose::ResolvedPlan;
use cellgov_boot::manifest::CheckpointTrigger;
use cellgov_time::Budget;

use crate::cli::boot_cmd::{anchor_plan, plan_max_steps, BootInputs};
use crate::cli::exit::CommandError;
use crate::cli::parse::value;
use crate::game;

use super::args::{BootOverrideArgs, BootSelection, TitleSelector};

/// The flags that `cellgov boot bench` and `cellgov boot bench-once` share.
#[derive(Debug, Clone, clap::Args)]
pub(crate) struct BenchArgs {
    #[command(flatten)]
    pub selector: TitleSelector,
    #[command(flatten)]
    pub selection: BootSelection,
    /// Step cap; defaults to the cap the anchor was recorded at.
    #[arg(long, value_name = "N")]
    pub max_steps: Option<usize>,
    /// Simulated-time budget for the run.
    #[arg(long, value_name = "N")]
    pub budget: Option<u64>,
    /// Stop condition, overriding the manifest's.
    #[arg(long, value_name = "process-exit|first-rsx-write|pc=0xADDR", value_parser = value::checkpoint)]
    pub checkpoint: Option<CheckpointTrigger>,
    /// Scan the title for unimplemented opcodes before booting.
    #[arg(long)]
    pub prescan: bool,
    /// Fault on a read of a reserved region instead of serving zeroes.
    #[arg(long)]
    pub strict_reserved: bool,
    /// One guest argv entry; repeat for more. Values may spell a flag.
    #[arg(long, value_name = "VALUE", allow_hyphen_values = true, action = clap::ArgAction::Append)]
    pub guest_arg: Vec<String>,
    /// Write the run's state trace here. It records a state hash per
    /// step, which makes the run a divergence diagnostic instead of a
    /// throughput measurement.
    #[arg(long, value_name = "PATH")]
    pub save_state_trace: Option<String>,
    /// Write a JSON profile of the regions that each load site reads.
    /// The profile also counts loads that the store buffer answers.
    /// Profiling invalidates throughput measurements.
    #[arg(long, value_name = "PATH")]
    pub save_load_profile: Option<String>,
    /// Index this measurement reports on its `BENCH_RESULT` line. A
    /// run set stamps each of its children.
    #[arg(long, value_name = "N")]
    pub run_index: Option<usize>,
    #[command(flatten)]
    pub overrides: BootOverrideArgs,
}

/// How one measurement stands in its run set.
pub(super) struct RunRole {
    /// Hold the run against its cell's committed anchor.
    pub(super) check_anchor: bool,
    /// The run's index in its set, which its `BENCH_RESULT` line reports.
    pub(super) run_index: usize,
}

/// `--max-steps`, else the cap the cell's anchor records.
pub(super) fn resolve_max_steps(
    args: &BenchArgs,
    plan: &ResolvedPlan,
    inputs: &BootInputs,
) -> Result<usize, CommandError> {
    match args.max_steps {
        Some(max_steps) => Ok(max_steps),
        None => plan_max_steps(plan, &inputs.title),
    }
}

/// The options every bench path measures one composed title under.
pub(super) fn bench_options<'a>(
    args: &'a BenchArgs,
    inputs: &'a BootInputs,
    plan: &'a ResolvedPlan,
    max_steps: usize,
    firmware_dir: Option<&'a str>,
    selection: game::SelectionArgs<'a>,
    role: RunRole,
) -> game::BenchOptions<'a> {
    game::BenchOptions {
        title: &inputs.title,
        elf_path: &inputs.elf_path,
        max_steps,
        plan: anchor_plan(plan),
        firmware_dir,
        composed_mounts: &inputs.composition.mounts,
        eboot_dirs: &inputs.composition.eboot_dirs,
        identity: &inputs.composition.identity,
        selection,
        strict_reserved: args.strict_reserved,
        checkpoint_override: args.checkpoint,
        budget_override: args.budget.map(Budget::new),
        prescan: args.prescan,
        guest_args: &args.guest_arg,
        check_anchor: role.check_anchor,
        run_index: role.run_index,
    }
}

/// Owns the selection arguments for a child process.
pub(super) struct OwnedSelection {
    fw: Option<String>,
    game_ver: Option<String>,
    firmware_dir: Option<String>,
    vfs_root: Option<String>,
}

impl OwnedSelection {
    pub(super) fn as_args(&self) -> game::SelectionArgs<'_> {
        game::SelectionArgs {
            fw: self.fw.as_deref(),
            game_ver: self.game_ver.as_deref(),
            firmware_dir: self.firmware_dir.as_deref(),
            vfs_root: self.vfs_root.as_deref(),
        }
    }
}

/// A path a child invocation must be able to spell back on its own
/// command line.
fn forwardable(path: Option<&Path>, flag: &str) -> Result<Option<String>, CommandError> {
    path.map(|p| {
        p.to_str().map(str::to_string).ok_or_else(|| {
            CommandError::failed(format!(
                "{flag} {} is not valid UTF-8, so a child run cannot be given it",
                p.display()
            ))
        })
    })
    .transpose()
}

pub(super) fn selection_args(
    selection: &BootSelection,
    vfs_flag: Option<&Path>,
) -> Result<OwnedSelection, CommandError> {
    Ok(OwnedSelection {
        fw: selection.fw.clone(),
        game_ver: selection.game_ver.clone(),
        firmware_dir: forwardable(selection.firmware_dir.as_deref(), "--firmware-dir")?,
        vfs_root: forwardable(vfs_flag, "--vfs-root")?,
    })
}

#[cfg(test)]
#[path = "tests/measure_tests.rs"]
mod tests;
