//! `cellgov boot bench-once`.

use cellgov_boot::compose::ResolvedPlan;
use cellgov_terminal::progress::ProgressBar;

use crate::cli::boot_cmd::{firmware_module_dir, resolve_boot_inputs};
use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::parse::{Globals, GlobalsRead, Reads, ReadsGlobals};
use crate::cli::reference::Examples;
use crate::cli::title::resolve_ps3_vfs_root;
use crate::game;
use crate::progress::BENCH_TASK;

use super::measure::{bench_options, resolve_max_steps, selection_args, BenchArgs, RunRole};

pub(super) const EXAMPLES: Examples = Examples {
    path: "boot bench-once",
    lines: &["cellgov boot bench-once --title flow --fw 4.93 --max-steps 50000"],
};

/// `cellgov boot bench-once`
#[derive(Debug, Clone, clap::Args)]
pub(crate) struct BenchOnceArgs {
    #[command(flatten)]
    pub bench: BenchArgs,
}

impl ReadsGlobals for BenchOnceArgs {
    fn globals_read(&self) -> GlobalsRead {
        GlobalsRead {
            vfs_root: Reads::Yes,
            format: Reads::No,
            quiet: Reads::Yes,
            verbose: Reads::No,
            force_ansi: Reads::No,
        }
    }
}

pub(super) fn run(
    args: &BenchOnceArgs,
    globals: &Globals,
) -> Result<CommandExitCode, CommandError> {
    let args = &args.bench;
    let vfs_flag = globals.vfs_root.as_deref();
    let vfs_root = resolve_ps3_vfs_root(vfs_flag)?;
    let mut inputs = resolve_boot_inputs(
        &args.selector,
        &args.selection,
        args.overrides.overrides(),
        &vfs_root,
        None,
        "boot bench-once",
    )?;
    // The run consumes the image while the options borrow the rest.
    let elf_data = std::mem::take(&mut inputs.elf_data);
    let plan = ResolvedPlan::resolve(&inputs.title, &inputs.composition);
    let max_steps = resolve_max_steps(args, &plan, &inputs)?;
    let firmware_dir = firmware_module_dir(&inputs.composition)?;
    let selection = selection_args(&args.selection, vfs_flag)?;
    let options = bench_options(
        args,
        &inputs,
        &plan,
        max_steps,
        firmware_dir.as_deref(),
        selection.as_args(),
        RunRole {
            // Only the parent run set can apply the anchor gate.
            check_anchor: false,
            run_index: args.run_index.unwrap_or(0),
        },
    );
    ProgressBar::run(
        globals.render().caps(),
        &BENCH_TASK,
        inputs.title.name(),
        |sink| {
            game::bench_boot_one_run(
                options,
                elf_data,
                inputs.authority_id,
                inputs.control_flags1,
                game::BenchOutputs {
                    state_trace: args.save_state_trace.as_deref(),
                    load_profile: args.save_load_profile.as_deref(),
                },
                sink,
            )
        },
    )
    .map_err(|error| CommandError::failed(error.to_string()))?;
    Ok(CommandExitCode::SUCCESS)
}
