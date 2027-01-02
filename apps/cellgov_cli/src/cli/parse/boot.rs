//! `cellgov boot run | bench | bench-once`.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use super::globals::{GlobalsRead, ReadsGlobals};
use super::value;
use crate::boot_log::{GuestLog, Level, Subject};
use crate::cli::args::CliArgError;
use crate::env_vars;
use cellgov_boot::manifest::CheckpointTrigger;
use cellgov_boot::prepare::{EngineOptions, PpuShadow};
use cellgov_compare::{BootOverrides, ConsoleIdentityOverride};

/// Each `boot bench --runs` sample costs a whole boot.
const MAX_BENCH_RUNS: usize = 25;

fn bench_runs(s: &str) -> Result<usize, CliArgError> {
    value::bounded_count(s, "runs", MAX_BENCH_RUNS)
}

/// `boot bench --all` joins this group to exclude single-title selectors.
const TITLE_SELECTOR_GROUP: &str = "title_selector";

/// Which installed title the boot runs.
#[derive(Debug, Clone, clap::Args)]
#[group(id = TITLE_SELECTOR_GROUP, required = true, multiple = false)]
pub(crate) struct TitleSelector {
    /// Short name from the title registry.
    #[arg(long, value_name = "NAME")]
    pub title: Option<String>,
    /// Content id (serial) from the title registry.
    #[arg(long, value_name = "ID")]
    pub content_id: Option<String>,
    /// A title manifest outside the registry.
    #[arg(long, value_name = "PATH")]
    pub title_manifest: Option<PathBuf>,
}

/// Which firmware and which content version the store composes.
#[derive(Debug, Clone, clap::Args)]
pub(crate) struct BootSelection {
    /// Installed firmware version. Without it, a disc title boots the
    /// firmware its record says it shipped with. Any other title, or a
    /// disc whose record names none, boots the only installed firmware.
    /// With none or several installed, the store refuses.
    #[arg(long, value_name = "VERSION")]
    pub fw: Option<String>,
    /// Installed content version; may be omitted when exactly one is a
    /// candidate.
    #[arg(long, value_name = "base|VERSION")]
    pub game_ver: Option<String>,
    /// A `sys/external` tree outside the store. Marks the run
    /// unmanaged, so it carries no firmware version.
    #[arg(long, value_name = "DIR", conflicts_with = "fw")]
    pub firmware_dir: Option<PathBuf>,
}

/// Clap carries this heading past the flattened [`BootOverrideArgs`].
/// Later arguments need an explicit heading.
pub(super) const BOOT_OVERRIDE_HEADING: &str =
    "Boot overrides (the anchor gates no run that sets one)";

/// The flags that set a run's [`BootOverrides`].
#[derive(Debug, Clone, Default, clap::Args)]
#[command(next_help_heading = BOOT_OVERRIDE_HEADING)]
pub(crate) struct BootOverrideArgs {
    /// Run no firmware module's module_start in the boot process.
    #[arg(long)]
    pub skip_module_start: bool,
    /// Serve the system-class bdj.self program authority id instead of
    /// the one the title's SELF names.
    #[arg(long)]
    pub force_system_authid: bool,
    /// Load the firmware module set at this 64K-aligned base inside the
    /// main region, instead of the first 64K page past the title image.
    /// A spawned child's firmware set loads at the same base.
    #[arg(long, value_name = "HEX", value_parser = value::hex_u64)]
    pub prx_base: Option<u64>,
    /// Run the LLE path of each module_start the boot stubs to CELL_OK.
    #[arg(long)]
    pub disable_module_start_hle_stubs: bool,
    /// Serve this console identity instead of the committed synthetic
    /// one: product code, product sub code and MAC address, such as
    /// 0x84,0x8,02:00:00:00:00:01. Never commit an artifact of such a run.
    #[arg(long, value_name = "CODE,SUB_CODE,MAC")]
    pub console_identity: Option<ConsoleIdentityOverride>,
}

impl BootOverrideArgs {
    /// The set the run identity carries and the boot applies.
    pub(crate) fn overrides(&self) -> BootOverrides {
        BootOverrides {
            skip_module_start: self.skip_module_start,
            force_system_authid: self.force_system_authid,
            prx_base: self.prx_base,
            disable_module_start_hle_stubs: self.disable_module_start_hle_stubs,
            console_identity: self.console_identity,
        }
    }
}

/// The flags and values from which [`BootOverrideArgs`] parses `overrides`.
pub(crate) fn override_flags(overrides: &BootOverrides) -> Vec<(&'static str, Option<String>)> {
    let BootOverrides {
        skip_module_start,
        force_system_authid,
        prx_base,
        disable_module_start_hle_stubs,
        console_identity,
    } = *overrides;
    let mut out = Vec::new();
    if skip_module_start {
        out.push(("--skip-module-start", None));
    }
    if force_system_authid {
        out.push(("--force-system-authid", None));
    }
    if let Some(base) = prx_base {
        out.push(("--prx-base", Some(format!("0x{base:x}"))));
    }
    if disable_module_start_hle_stubs {
        out.push(("--disable-module-start-hle-stubs", None));
    }
    if let Some(identity) = console_identity {
        out.push(("--console-identity", Some(identity.to_string())));
    }
    out
}

/// Where a boot puts the text that the guest prints.
#[derive(Debug, Clone, Default, clap::Args)]
pub(crate) struct GuestOutputArgs {
    /// Do not show the text that the guest prints. Without this flag or
    /// --quiet, each line of it goes to stderr after the prefix `guest: `.
    #[arg(long)]
    pub no_guest_output: bool,
    /// Write the bytes that the guest prints to this file, unchanged, also
    /// when the text is not shown.
    #[arg(long, value_name = "FILE")]
    pub guest_output: Option<PathBuf>,
}

/// Where a boot keeps its log, and what the log has.
#[derive(Debug, Clone, Default, clap::Args)]
pub(crate) struct BootLogArgs {
    /// Write no log of this boot.
    #[arg(long, conflicts_with = "log_dir")]
    pub no_log: bool,
    /// Keep the logs of the last boots in this directory, instead of
    /// `log/` in the directory that encloses the PS3 VFS root.
    #[arg(long, value_name = "DIR")]
    pub log_dir: Option<PathBuf>,
    /// Write CellGov's messages down to this level to the log. The option never
    /// filters `kernel.tty`, `game.tty` or the guest's lines in `timeline.log`.
    /// The recent calls are written at every level.
    #[arg(long, value_enum, value_name = "LEVEL", default_value_t)]
    pub log_level: LogLevelArg,
}

/// The lowest level that `--log-level` selects.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum LogLevelArg {
    /// What ended the run.
    Fatal,
    /// Also what failed while the run went on.
    Error,
    /// Also each stubbed or assumed result.
    Warn,
    /// Also the boot stages and the summaries.
    #[default]
    Info,
    /// Also each call of the guest, and other details.
    Debug,
    /// Also each step, if the boot has `--trace`.
    Trace,
}

impl From<LogLevelArg> for Level {
    fn from(arg: LogLevelArg) -> Self {
        match arg {
            LogLevelArg::Fatal => Self::Fatal,
            LogLevelArg::Error => Self::Error,
            LogLevelArg::Warn => Self::Warn,
            LogLevelArg::Info => Self::Info,
            LogLevelArg::Debug => Self::Debug,
            LogLevelArg::Trace => Self::Trace,
        }
    }
}

impl BootLogArgs {
    /// Keeps the lines that the command prints from here on for its log.
    pub(crate) fn hold(&self) {
        if !self.no_log {
            crate::boot_log::hold();
        }
    }

    /// Starts the log of the boot; see [`crate::boot_log::open`].
    pub(crate) fn open(&self, vfs_root: &Path, subject: &Subject) -> Option<GuestLog> {
        if self.no_log {
            return None;
        }
        crate::boot_log::open(&self.directory(vfs_root), subject, self.log_level.into())
    }

    pub(crate) fn directory(&self, vfs_root: &Path) -> PathBuf {
        match &self.log_dir {
            Some(dir) => dir.clone(),
            None => crate::cli::keys::install_root_of(vfs_root).join("log"),
        }
    }
}

/// The outcomes `boot run` has beyond the shared 0-5 contract.
const BOOT_RUN_EXIT_CODES: &str = "Exit codes particular to this command:
  10  the guest faulted
  11  the step cap was reached before the checkpoint
  12  simulated time ran out before a terminal state
  13  the run completed but lost a syscall-wake response
  14  a --save-observation or --save-boot-summary artifact could not
      be produced";

/// The outcomes `boot bench` has beyond the shared 0-5 contract, and
/// how a sweep folds its cells' outcomes into one status.
const BOOT_BENCH_EXIT_CODES: &str = "Exit codes particular to this command:
  15  --strict-perf is set and the run set reaches no throughput
      verdict

With --all, every declared cell of every registry title runs in turn,
one summary line each, and the status is the worst cell's: 3 when a
set broke determinism, 5 when a cell moved off its anchor, 4 when a
cell's boot failed, 15 as above, 1 when a declared cell has no anchor
or no cell ran at all. A cell the registry declares pending, or whose
firmware or dump is not installed, is reported by name and gates
nothing.";

/// `cellgov boot run`
#[derive(Debug, Clone, clap::Args)]
#[command(after_help = BOOT_RUN_EXIT_CODES)]
pub(crate) struct BootRunArgs {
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

impl ReadsGlobals for BootRunArgs {
    fn globals_read(&self) -> GlobalsRead {
        GlobalsRead {
            vfs_root: true,
            format: false,
            quiet: true,
            verbose: false,
            force_ansi: true,
        }
    }
}

impl BootRunArgs {
    /// The interpreter and commit paths the run takes.
    pub(crate) fn engine(&self) -> EngineOptions {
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

/// `cellgov boot bench` and `cellgov boot bench-once`.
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

impl ReadsGlobals for BenchArgs {
    fn globals_read(&self) -> GlobalsRead {
        GlobalsRead {
            vfs_root: true,
            format: false,
            quiet: true,
            verbose: false,
            force_ansi: true,
        }
    }
}

/// `cellgov boot bench` -- the run set, which alone gates on the
/// anchor.
#[derive(Debug, Clone, clap::Args)]
#[command(after_help = BOOT_BENCH_EXIT_CODES)]
pub(crate) struct BenchGateArgs {
    #[command(flatten)]
    pub bench: BenchArgs,
    // Each arg below names its own heading; see `BOOT_OVERRIDE_HEADING`.
    /// Gate every declared cell of every registry title, one after
    /// another; `--fw` / `--game-ver` narrow the cells.
    #[arg(long, group = TITLE_SELECTOR_GROUP, help_heading = None::<&'static str>)]
    pub all: bool,
    /// Drop the anchor gate for a measurement-only run.
    #[arg(long, help_heading = None::<&'static str>)]
    pub no_anchor_check: bool,
    /// Subprocess measurements to take. With `1` the determinism gate
    /// compares nothing, and the set reports that.
    #[arg(long, value_name = "N", default_value_t = crate::game::BENCH_DEFAULT_RUNS, value_parser = bench_runs, help_heading = None::<&'static str>)]
    pub runs: usize,
    /// Fail when the runs reach no throughput verdict. Use it only on
    /// a host that runs nothing else; elsewhere the spread measures
    /// the host.
    #[arg(long, help_heading = None::<&'static str>)]
    pub strict_perf: bool,
    /// With `--all`, write the sweep's tally here as tab-separated
    /// rows: a `cells`, `verdict` header, then one count per verdict.
    // The required selector group and these conflicts limit the tally to `--all`.
    #[arg(long, value_name = "PATH", conflicts_with_all = ["title", "content_id", "title_manifest"], help_heading = None::<&'static str>)]
    pub save_tally: Option<PathBuf>,
}

impl ReadsGlobals for BenchGateArgs {
    fn globals_read(&self) -> GlobalsRead {
        GlobalsRead {
            vfs_root: true,
            format: false,
            quiet: true,
            verbose: false,
            force_ansi: true,
        }
    }
}

#[cfg(test)]
#[path = "tests/boot_engine_parse_tests.rs"]
mod engine_parse_tests;
