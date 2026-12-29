//! `boot run`: the run itself and its exit classification.

use std::path::Path;
use std::rc::Rc;

use cellgov_compare::{AppVersion, BootOutcome};
use cellgov_terminal::caps::RenderFlags;
use cellgov_terminal::progress::ProgressBar;
use cellgov_time::Budget;

use crate::boot_log::Subject;
use crate::game;
use crate::guest_output::GuestOutput;
use crate::progress::RUN_TASK;
use cellgov_boot::compose::{BootComposition, ExecutionOverrides, FirmwareChoice, ResolvedPlan};
use cellgov_boot::manifest::{GameSource, TitleManifest};

use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::exit_codes;
use crate::cli::parse::BootRunArgs;
use crate::cli::title::resolve_ps3_vfs_root;

use super::compose::firmware_module_dir;
use super::inputs::resolve_boot_inputs;

/// `boot run` terminated with a guest fault.
const EXIT_RUN_GAME_FAULT: i32 = exit_codes::command_specific(10);
/// `boot run` reached `--max-steps` without hitting the configured
/// checkpoint.
const EXIT_RUN_GAME_MAX_STEPS: i32 = exit_codes::command_specific(11);
/// `boot run` exhausted simulated time before reaching a terminal
/// state.
const EXIT_RUN_GAME_TIME_OVERFLOW: i32 = exit_codes::command_specific(12);
/// `boot run` completed but the loop logged an anomaly that violates
/// the determinism contract (lost syscall-wake responses).
const EXIT_RUN_GAME_CRITICAL_ANOMALY: i32 = exit_codes::command_specific(13);
/// `boot run` failed to save a requested `--save-observation` /
/// `--save-boot-summary` artifact; `ObservationSaveError` says which
/// failures leave a partial file. A `--save-state-trace` write failure
/// takes the shared failed status instead.
const EXIT_RUN_GAME_SAVE_ARTIFACT: i32 = exit_codes::command_specific(14);

pub(crate) fn run_game(
    args: &BootRunArgs,
    vfs_flag: Option<&Path>,
    render: RenderFlags,
) -> Result<CommandExitCode, CommandError> {
    args.log.hold();
    let observation_regions = match args.observation_manifest.as_deref() {
        Some(path) => Some(
            cellgov_compare::checkpoint_manifest::load(Path::new(path))
                .map_err(|error| CommandError::failed(format!("--observation-manifest: {error}")))?
                .region_descriptors(),
        ),
        None => None,
    };
    let vfs_root = resolve_ps3_vfs_root(vfs_flag)?;
    let inputs = resolve_boot_inputs(
        &args.selector,
        &args.selection,
        args.overrides.overrides(),
        &vfs_root,
        args.elf_path.as_deref(),
        "boot run",
    )?;
    let firmware_dir = firmware_module_dir(&inputs.composition)?;
    let plan = ResolvedPlan::resolve(&inputs.title, &inputs.composition);
    let ends_at_cell_checkpoint = cellgov_boot::step_loop::step_loop_ends_at(
        inputs.title.checkpoint_trigger(),
        plan.checkpoint,
    );
    let finish_line = game::anchor_finish_line(
        &inputs.title.content_id,
        plan.cell.as_ref(),
        run_retargets_anchor(args, !ends_at_cell_checkpoint),
    );
    let guest_output = GuestOutput::open(
        &args.guest_output,
        render.quiet,
        &args.named_files(&inputs.elf_path, std::env::var_os),
    )
    .map_err(|e| boot_run_error(&e))?;
    let subject = log_subject(&inputs.title, &inputs.composition);
    let guest_output = guest_output.with_log(args.log.open(&vfs_root, &subject));
    let result = ProgressBar::run(render.caps(), &RUN_TASK, inputs.title.name(), |sink| {
        game::run_game(
            game::RunExecution {
                title: cellgov_boot::prepare::TitleOptions {
                    manifest: &inputs.title,
                    elf_path: &inputs.elf_path,
                    elf_data: inputs.elf_data,
                    authority_id: inputs.authority_id,
                    control_flags1: inputs.control_flags1,
                    firmware_dir: firmware_dir.as_deref(),
                    composed_mounts: &inputs.composition.mounts,
                    eboot_dirs: &inputs.composition.eboot_dirs,
                    identity: &inputs.composition.identity,
                },
                limits: cellgov_boot::prepare::ExecutionOptions {
                    runtime_max_steps: args.max_steps,
                    budget_override: args.budget.map(Budget::new),
                    strict_reserved: args.strict_reserved,
                    capture_state_trace: args.save_state_trace.is_some(),
                    guest_args: &args.guest_arg,
                    patch_bytes: args.patch_byte.as_deref().unwrap_or(&[]),
                    engine: args.engine(),
                },
            },
            game::RunArtifacts {
                observation: args.save_observation.as_deref(),
                observation_regions: observation_regions.as_deref(),
                boot_summary: args.save_boot_summary.as_deref(),
                state_trace: args.save_state_trace.as_deref(),
                spu_local_store: args.save_spu_local_store.as_deref().map(|path| {
                    game::SpuLocalStoreRequest {
                        path,
                        unit: args.spu_unit,
                    }
                }),
                operand_profile: args.save_operand_profile.as_deref(),
            },
            game::RunReporting {
                boot: cellgov_boot::prepare::DiagnosticOptions {
                    print_banner: true,
                    prescan: args.prescan,
                    profile_pairs: args.profile_pairs || args.save_operand_profile.is_some(),
                    dump_at_pc: args.dump_at_pc,
                    dump_skip: args.dump_skip,
                    dump_mem_boot_addrs: args.dump_mem_boot.as_deref().unwrap_or(&[]),
                    dump_mem_fault_ranges: args.dump_mem_fault.as_deref().unwrap_or(&[]),
                },
                trace: args.trace,
                profile: args.profile,
                state_hash_census: args.state_hash_census,
                progress: sink,
                finish_line,
                guest_output: Rc::new(guest_output),
            },
        )
    });
    let summary = match result {
        Ok(s) => s,
        Err(e) => {
            if e.is_report_artifact_failure() {
                return Err(CommandError::status(
                    EXIT_RUN_GAME_SAVE_ARTIFACT,
                    format!("boot run: {e}"),
                ));
            }
            return Err(boot_run_error(&e));
        }
    };
    let code = classify_run_game_exit(&summary);
    crate::boot_log::stopped(crate::boot_log::Stop {
        outcome: outcome_text(&summary, code),
        steps: summary.steps,
    });
    Ok(CommandExitCode::new(code))
}

/// The title and the firmware of a boot, for the head of its log.
///
/// The content ID of a title built beside its manifest can be the name of a
/// host directory, so the head has the short name of such a title.
fn log_subject(title: &TitleManifest, composition: &BootComposition) -> Subject {
    let id = match &title.source {
        GameSource::ManifestRelative { .. } => title.name(),
        GameSource::Hdd | GameSource::Disc | GameSource::FirmwareExec { .. } => {
            title.content_id.as_str()
        }
    };
    let game = composition.identity.game.as_ref();
    let version = game.and_then(|game| game.app_version.as_ref());
    let version = version.map_or("version unknown", AppVersion::value);
    Subject {
        title: Some(format!("{id} {version}, {}", title.display_name())),
        firmware: match &composition.firmware {
            FirmwareChoice::Managed(managed) => Some(managed.entry.version.clone()),
            FirmwareChoice::Unmanaged { .. } => None,
            FirmwareChoice::None => Some("none".to_string()),
        },
    }
}

/// The outcome of a boot that ended with `code`, for its log.
fn outcome_text(summary: &game::RunSummary, code: i32) -> &'static str {
    if code == EXIT_RUN_GAME_CRITICAL_ANOMALY {
        return "lost wake response";
    }
    match summary.outcome {
        BootOutcome::ProcessExit => "process exit",
        BootOutcome::RsxWriteCheckpoint | BootOutcome::PcReached(_) => "checkpoint",
        BootOutcome::Fault => "guest fault",
        BootOutcome::MaxSteps => "step cap",
        BootOutcome::TimeOverflow => "guest time overflow",
    }
}

pub(super) fn boot_run_error(error: &impl std::fmt::Display) -> CommandError {
    CommandError::failed(format!("boot run: {error}"))
}

/// Returns whether the anchor step count is unsuitable for this run.
///
/// Pass `true` for `checkpoint_elsewhere` if the run does not stop at the anchor's checkpoint.
/// See [`cellgov_boot::step_loop::step_loop_ends_at`].
/// `--max-steps` does not count: it can end the run early, but it does not change the
/// trajectory. `--dump-at-pc` counts because it ends the run at its break.
/// For flags shared with `boot bench`, see [`ExecutionOverrides::trajectory_overrides`].
pub(super) fn run_retargets_anchor(args: &BootRunArgs, checkpoint_elsewhere: bool) -> bool {
    let overrides = args.overrides.overrides();
    let shared = ExecutionOverrides {
        budget: args.budget.map(Budget::new),
        strict_reserved: args.strict_reserved,
        guest_args: &args.guest_arg,
        boot: &overrides,
    };
    args.elf_path.is_some()
        || !shared.trajectory_overrides().is_empty()
        || args.patch_byte.as_ref().is_some_and(|p| !p.is_empty())
        || args.dump_at_pc.is_some()
        || checkpoint_elsewhere
}

/// A lost syscall-wake response overrides a clean exit status.
fn classify_run_game_exit(summary: &game::RunSummary) -> i32 {
    let outcome_code = match summary.outcome {
        BootOutcome::ProcessExit | BootOutcome::RsxWriteCheckpoint | BootOutcome::PcReached(_) => 0,
        BootOutcome::Fault => EXIT_RUN_GAME_FAULT,
        BootOutcome::MaxSteps => EXIT_RUN_GAME_MAX_STEPS,
        BootOutcome::TimeOverflow => EXIT_RUN_GAME_TIME_OVERFLOW,
    };
    if outcome_code == 0 && summary.had_critical_anomaly {
        return EXIT_RUN_GAME_CRITICAL_ANOMALY;
    }
    outcome_code
}

#[cfg(test)]
#[path = "tests/boot_run_finish_line_tests.rs"]
mod boot_run_finish_line_tests;

#[cfg(test)]
#[path = "tests/boot_run_outcome_tests.rs"]
mod boot_run_outcome_tests;

#[cfg(test)]
#[path = "tests/boot_run_override_finish_line_tests.rs"]
mod boot_run_override_finish_line_tests;
