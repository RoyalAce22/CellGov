//! `cellgov boot run`.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use cellgov_compare::{AppVersion, BootOutcome};
use cellgov_terminal::progress::ProgressBar;
use cellgov_time::Budget;

use crate::boot_log::Subject;
use crate::composition::banner::shown_id;
use crate::env_vars;
use crate::game;
use crate::guest_output::GuestOutput;
use crate::progress::RUN_TASK;
use cellgov_boot::compose::{BootComposition, ExecutionOverrides, FirmwareChoice, ResolvedPlan};
use cellgov_boot::manifest::TitleManifest;
use cellgov_boot::prepare::{EngineOptions, PpuShadow};

use crate::cli::boot_cmd::{firmware_module_dir, resolve_boot_inputs};
use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::exit_codes;
use crate::cli::parse::{value, Globals, GlobalsRead, Reads, ReadsGlobals};
use crate::cli::reference::Examples;
use crate::cli::title::resolve_ps3_vfs_root;

use super::args::{BootLogArgs, BootOverrideArgs, BootSelection, GuestOutputArgs, TitleSelector};

/// The outcomes `boot run` has beyond the shared 0-5 contract.
const EXIT_CODES: &str = "Exit codes particular to this command:
  10  the guest faulted
  11  the step cap was reached before the checkpoint
  12  simulated time ran out before a terminal state
  13  the run completed but lost a syscall-wake response
  14  a --save-observation or --save-boot-summary artifact could not
      be produced";

pub(super) const EXAMPLES: Examples = Examples {
    path: "boot run",
    lines: &[
        "cellgov boot run --title flow --fw 4.93",
        "cellgov boot run --title sshd --fw 4.93 --max-steps 200000 --prescan",
        "cellgov boot run --title wipeout --fw 4.93 --trace --save-state-trace wipeout.state",
    ],
};

/// `cellgov boot run`
#[derive(Debug, Clone, clap::Args)]
#[command(after_help = EXIT_CODES)]
pub(crate) struct RunArgs {
    #[command(flatten)]
    pub selector: TitleSelector,
    #[command(flatten)]
    pub selection: BootSelection,
    /// Boot this executable instead of the one the composition
    /// resolves.
    #[arg(value_name = "ELF")]
    pub elf_path: Option<String>,
    /// Retire at most this many steps.
    #[arg(long, value_name = "N", default_value_t = 100_000)]
    pub max_steps: usize,
    /// Simulated-time budget for the run.
    #[arg(long, value_name = "N")]
    pub budget: Option<u64>,
    /// Emit the binary trace stream.
    #[arg(long)]
    pub trace: bool,
    /// Report per-opcode execution counts.
    #[arg(long)]
    pub profile: bool,
    /// Report the hottest consecutive opcode pairs.
    #[arg(long)]
    pub profile_pairs: bool,
    /// Count the PPU states the run passes through and how many share a
    /// state hash. Holds 32 bytes per dispatched instruction until the run
    /// ends.
    #[arg(long)]
    pub state_hash_census: bool,
    /// Fault on a read of a reserved region instead of serving zeroes.
    #[arg(long)]
    pub strict_reserved: bool,
    /// Scan the title for unimplemented opcodes before booting.
    #[arg(long)]
    pub prescan: bool,
    /// Dump PPU state each time this guest PC retires.
    #[arg(long, value_name = "HEX", value_parser = value::hex_u64)]
    pub dump_at_pc: Option<u64>,
    /// Skip this many `--dump-at-pc` hits before dumping.
    #[arg(long, value_name = "N", default_value_t = 0, requires = "dump_at_pc")]
    pub dump_skip: u32,
    /// Guest addresses to dump once the image is loaded.
    #[arg(long, value_name = "HEX[,HEX]", value_delimiter = ',', value_parser = value::hex_addr)]
    pub dump_mem_boot: Option<Vec<u64>>,
    /// Guest ranges to dump if the run faults.
    #[arg(long, value_name = "HEX[:LEN][,...]", value_delimiter = ',', value_parser = value::dump_mem_fault_range)]
    pub dump_mem_fault: Option<Vec<(u64, u64)>>,
    /// Bytes to overwrite in the loaded image before the first step. A
    /// page of a read-only segment refuses them.
    #[arg(long, value_name = "ADDR=VALUE[,...]", value_delimiter = ',', value_parser = value::patch_byte_pair)]
    pub patch_byte: Option<Vec<(u64, u8)>>,
    /// Write the run's observation JSON here.
    #[arg(long, value_name = "PATH")]
    pub save_observation: Option<String>,
    /// Checkpoint manifest naming the regions the observation covers.
    #[arg(long, value_name = "PATH", requires = "save_observation")]
    pub observation_manifest: Option<String>,
    /// Write the run's boot summary JSON here.
    #[arg(long, value_name = "PATH")]
    pub save_boot_summary: Option<String>,
    /// Write the run's state trace here.
    #[arg(long, value_name = "PATH")]
    pub save_state_trace: Option<String>,
    /// Write one SPU unit's local store and PC here when the run stops.
    #[arg(long, value_name = "PATH")]
    pub save_spu_local_store: Option<String>,
    /// The SPU unit --save-spu-local-store captures, when the run holds
    /// several.
    #[arg(long, value_name = "ID", requires = "save_spu_local_store")]
    pub spu_unit: Option<u64>,
    /// Count every retired PPU instruction by its operand classes, fused
    /// halves included, and write the ranking JSON here.
    #[arg(long, value_name = "PATH")]
    pub save_operand_profile: Option<String>,
    /// One guest argv entry; repeat for more. Values may spell a flag.
    #[arg(long, value_name = "VALUE", allow_hyphen_values = true, action = clap::ArgAction::Append)]
    pub guest_arg: Vec<String>,
    /// Select predecode passes for the primary PPU thread and any PPU thread
    /// that the guest creates before its first process spawn.
    #[arg(long, value_enum, value_name = "PASSES", default_value_t = PpuShadowArg::Fused)]
    pub ppu_shadow: PpuShadowArg,
    /// Commit every step through the full commit path.
    #[arg(long)]
    pub no_trivial_commit: bool,
    #[command(flatten)]
    pub guest_output: GuestOutputArgs,
    #[command(flatten)]
    pub log: BootLogArgs,
    #[command(flatten)]
    pub overrides: BootOverrideArgs,
}

impl ReadsGlobals for RunArgs {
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

impl RunArgs {
    /// The interpreter and commit paths the run takes.
    fn engine(&self) -> EngineOptions {
        EngineOptions {
            ppu_shadow: self.ppu_shadow.into(),
            trivial_commit_fast_path: !self.no_trivial_commit,
        }
    }

    /// The role and the path of each file that the run reads or writes by
    /// name, except the `--guest-output` file. `elf_path` is the resolved
    /// executable, and `var` gives the value of an environment variable.
    pub(crate) fn named_files(
        &self,
        elf_path: &str,
        var: impl Fn(&'static str) -> Option<OsString>,
    ) -> Vec<(&'static str, PathBuf)> {
        let title_manifest = self.selector.title_manifest.clone();
        let captures = [
            env_vars::HLE_RETURN_WATCH_PATH,
            env_vars::STORE_WATCH_PATH,
            env_vars::VALUE_SAMPLE_PATH,
        ];
        [
            ("the executable", Some(elf_path)),
            (
                "--observation-manifest",
                self.observation_manifest.as_deref(),
            ),
            ("--save-observation", self.save_observation.as_deref()),
            ("--save-boot-summary", self.save_boot_summary.as_deref()),
            ("--save-state-trace", self.save_state_trace.as_deref()),
            (
                "--save-spu-local-store",
                self.save_spu_local_store.as_deref(),
            ),
            (
                "--save-operand-profile",
                self.save_operand_profile.as_deref(),
            ),
        ]
        .into_iter()
        .filter_map(|(role, path)| Some((role, PathBuf::from(path?))))
        .chain(title_manifest.map(|path| ("--title-manifest", path)))
        .chain(
            captures
                .into_iter()
                .filter_map(|name| Some((name, PathBuf::from(var(name)?)))),
        )
        .collect()
    }
}

/// The predecode passes `--ppu-shadow` selects.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum PpuShadowArg {
    /// No shadow: the PPU decodes each instruction it fetches.
    Off,
    /// Decode and quickening, without fused pairs.
    Quickened,
    /// Decode, quickening and fused pairs.
    Fused,
}

impl From<PpuShadowArg> for PpuShadow {
    fn from(arg: PpuShadowArg) -> Self {
        match arg {
            PpuShadowArg::Off => Self::Off,
            PpuShadowArg::Quickened => Self::Quickened,
            PpuShadowArg::Fused => Self::Fused,
        }
    }
}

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

pub(super) fn run(args: &RunArgs, globals: &Globals) -> Result<CommandExitCode, CommandError> {
    let render = globals.render();
    args.log.hold();
    let observation_regions = match args.observation_manifest.as_deref() {
        Some(path) => Some(
            cellgov_compare::checkpoint_manifest::load(Path::new(path))
                .map_err(|error| CommandError::failed(format!("--observation-manifest: {error}")))?
                .region_descriptors(),
        ),
        None => None,
    };
    let vfs_root = resolve_ps3_vfs_root(globals.vfs_root.as_deref())?;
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
fn log_subject(title: &TitleManifest, composition: &BootComposition) -> Subject {
    let id = shown_id(title);
    let game = composition.identity.game.as_ref();
    let version = game.and_then(|game| game.app_version.as_ref());
    let version = version.map_or("version unknown", AppVersion::value);
    Subject {
        id: Some(id.to_string()),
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

fn boot_run_error(error: &impl std::fmt::Display) -> CommandError {
    CommandError::failed(format!("boot run: {error}"))
}

/// Returns whether the anchor step count is unsuitable for this run.
///
/// Pass `true` for `checkpoint_elsewhere` if the run does not stop at the anchor's checkpoint.
/// See [`cellgov_boot::step_loop::step_loop_ends_at`].
/// `--max-steps` does not count: it can end the run early, but it does not change the
/// trajectory. `--dump-at-pc` counts because it ends the run at its break.
/// For flags shared with `boot bench`, see [`ExecutionOverrides::trajectory_overrides`].
fn run_retargets_anchor(args: &RunArgs, checkpoint_elsewhere: bool) -> bool {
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
#[path = "tests/run_engine_parse_tests.rs"]
mod engine_parse_tests;

#[cfg(test)]
#[path = "tests/run_finish_line_tests.rs"]
mod finish_line_tests;

#[cfg(test)]
#[path = "tests/run_outcome_tests.rs"]
mod outcome_tests;

#[cfg(test)]
#[path = "tests/run_override_finish_line_tests.rs"]
mod override_finish_line_tests;
