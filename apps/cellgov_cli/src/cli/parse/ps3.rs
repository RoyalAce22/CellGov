//! `cellgov ps3 ...`: the PS3 runner's verbs against a retail console.
//!
//! Each verb's flags are the runner's own, one for one; the
//! front-end parity test holds them to `runner_ps3::cli::Verb::flags`.

use std::path::PathBuf;

/// The statuses the runner's failures map to beyond the shared 0-5
/// contract.
pub(crate) const PS3_EXIT_CODES: &str = "Exit codes particular to this command:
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

/// `cellgov ps3 ...`
#[derive(Debug, clap::Subcommand)]
pub(crate) enum Ps3Command {
    /// Read the console's identity and check it against the claimed profile.
    #[command(after_help = PS3_EXIT_CODES)]
    Status(Ps3Identity),
    /// Copy a packaged microtest to the console.
    #[command(after_help = PS3_EXIT_CODES)]
    Deploy(Ps3DeployArgs),
    /// Start the deployed test and wait for its result.
    #[command(after_help = PS3_EXIT_CODES)]
    Run(Ps3RunArgs),
    /// Copy the result file to this machine.
    #[command(after_help = PS3_EXIT_CODES)]
    Fetch(Ps3FetchArgs),
    /// Remove the package and the result from the console.
    #[command(after_help = PS3_EXIT_CODES)]
    Cleanup(Ps3ManifestArgs),
    /// Deploy, run, fetch and clean up, writing a committed capture.
    #[command(after_help = PS3_EXIT_CODES)]
    Capture(Ps3CaptureArgs),
    /// Convert a fetched frame into an observation, offline.
    #[command(after_help = PS3_EXIT_CODES)]
    Convert(Ps3ConvertArgs),
    /// Remove a stale lease on a console.
    #[command(after_help = PS3_EXIT_CODES)]
    Unlock(Ps3UnlockArgs),
    /// Read words of console memory through webMAN's peek pages, as TSV.
    #[command(after_help = PS3_EXIT_CODES)]
    Peek(Ps3PeekArgs),
}

/// `cellgov ps3 peek`
#[derive(Debug, Clone, clap::Args)]
pub(crate) struct Ps3PeekArgs {
    /// The console (default: CELLGOV_PS3_HOST).
    #[arg(long, value_name = "HOST")]
    pub host: Option<String>,
    /// The memory to read: lv1 (the hypervisor) or lv2 (the kernel).
    #[arg(long, value_name = "SPACE", value_parser = runner_ps3::cli::parse_space)]
    pub space: runner_ps3::peek::Space,
    /// The bytes of each word: 1, 2, 4 or 8.
    #[arg(long, value_name = "N", value_parser = runner_ps3::cli::parse_width)]
    pub width: u8,
    /// Each word's address, 0x hex, separated by commas.
    #[arg(long, value_name = "ADDR[,ADDR...]", value_parser = runner_ps3::cli::parse_addresses)]
    pub address: AddressList,
    /// The reads of each page (default: 2).
    #[arg(long, value_name = "N", value_parser = runner_ps3::cli::parse_reads)]
    pub reads: Option<u32>,
    /// Where to write the TSV (default: stdout).
    #[arg(long, value_name = "FILE")]
    pub out: Option<PathBuf>,
}

/// The addresses one `--address` names; one value, so clap does not read
/// it as a repeated flag.
pub(crate) type AddressList = Vec<u64>;

/// `--debugger`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum Ps3Debugger {
    /// No debugger holds the console.
    None,
    /// A debugger holds the console.
    Attached,
}

/// The identity flags every verb that talks to the console takes.
#[derive(Debug, Clone, Default, clap::Args)]
pub(crate) struct Ps3Identity {
    /// The console (default: CELLGOV_PS3_HOST).
    #[arg(long, value_name = "HOST")]
    pub host: Option<String>,
    /// The console profile this run claims (default: CELLGOV_PS3_PROFILE).
    #[arg(long, value_name = "NAME")]
    pub profile: Option<String>,
    /// The profiles file (default: tests/micro/console_profiles.toml under
    /// the workspace root).
    #[arg(long, value_name = "FILE")]
    pub profiles: Option<PathBuf>,
    /// The console's model, which the status page does not state.
    #[arg(long, value_name = "MODEL")]
    pub model: Option<String>,
    /// The CFW name and build, which the status page does not state.
    #[arg(long, value_name = "CFW")]
    pub cfw: Option<String>,
    /// Whether a debugger holds the console.
    #[arg(long, value_enum)]
    pub debugger: Option<Ps3Debugger>,
}

/// `cellgov ps3 cleanup`, and the part every verb with a package shares.
#[derive(Debug, Clone, clap::Args)]
#[group(id = "test", required = true, multiple = false, args = ["manifest", "case"])]
pub(crate) struct Ps3ManifestArgs {
    #[command(flatten)]
    pub identity: Ps3Identity,
    /// The microtest's manifest.toml. The command refuses a family manifest.
    #[arg(long, value_name = "FILE")]
    pub manifest: Option<PathBuf>,
    /// The ID of a microtest or a family case in the workspace suite.
    #[arg(long, value_name = "ID")]
    pub case: Option<String>,
}

/// `cellgov ps3 deploy`
#[derive(Debug, Clone, clap::Args)]
pub(crate) struct Ps3DeployArgs {
    #[command(flatten)]
    pub target: Ps3ManifestArgs,
    /// Empty an occupied game directory before the deploy; asks first, and
    /// --yes answers.
    #[arg(long)]
    pub reclaim: bool,
    /// Wait for a hot console to cool below the profiles file's floor
    /// instead of refusing.
    #[arg(long)]
    pub wait_cool: bool,
}

/// `cellgov ps3 run`
#[derive(Debug, Clone, clap::Args)]
pub(crate) struct Ps3RunArgs {
    #[command(flatten)]
    pub target: Ps3ManifestArgs,
    /// The wait between polls for the result, in milliseconds
    /// (default: 500).
    #[arg(long, value_name = "N", value_parser = clap::value_parser!(u64).range(1..))]
    pub poll_ms: Option<u64>,
    /// Wait for a hot console to cool below the profiles file's floor
    /// instead of refusing.
    #[arg(long)]
    pub wait_cool: bool,
}

/// `cellgov ps3 fetch`
#[derive(Debug, Clone, clap::Args)]
pub(crate) struct Ps3FetchArgs {
    #[command(flatten)]
    pub target: Ps3ManifestArgs,
    /// Where to write the result file.
    #[arg(long, value_name = "FILE")]
    pub out: PathBuf,
    /// Wait for a hot console to cool below the profiles file's floor
    /// instead of refusing.
    #[arg(long)]
    pub wait_cool: bool,
}

/// `cellgov ps3 capture`
#[derive(Debug, Clone, clap::Args)]
pub(crate) struct Ps3CaptureArgs {
    #[command(flatten)]
    pub target: Ps3ManifestArgs,
    /// The harness revision the capture records; the runner reads no git.
    #[arg(long, value_name = "SHA")]
    pub harness_revision: String,
    /// The capture directory (default: ps3/PROFILE/ beside the manifest,
    /// and ps3/PROFILE/CASE/ for a family case).
    #[arg(long, value_name = "DIR")]
    pub out: Option<PathBuf>,
    /// The wait between polls for the result, in milliseconds
    /// (default: 500).
    #[arg(long, value_name = "N", value_parser = clap::value_parser!(u64).range(1..))]
    pub poll_ms: Option<u64>,
    /// Empty an occupied game directory before the deploy; asks first, and
    /// --yes answers.
    #[arg(long)]
    pub reclaim: bool,
    /// Leave the package on the console after the capture.
    #[arg(long)]
    pub keep_deployed: bool,
    /// Replace a committed capture; needs --reason.
    #[arg(long, requires = "reason")]
    pub recapture: bool,
    /// Why this capture replaces the committed one; the provenance records it.
    #[arg(long, value_name = "TEXT", requires = "recapture")]
    pub reason: Option<String>,
    /// Wait for a hot console to cool below the profiles file's floor
    /// instead of refusing.
    #[arg(long)]
    pub wait_cool: bool,
}

/// `cellgov ps3 convert`
#[derive(Debug, Clone, clap::Args)]
pub(crate) struct Ps3ConvertArgs {
    /// The fetched CGOV frame.
    #[arg(long, value_name = "FILE")]
    pub frame: PathBuf,
    /// The microtest's manifest.toml.
    #[arg(long, value_name = "FILE")]
    pub manifest: PathBuf,
    /// The console profile the capture ran under (default:
    /// CELLGOV_PS3_PROFILE).
    #[arg(long, value_name = "NAME")]
    pub profile: Option<String>,
    /// The profiles file (default: tests/micro/console_profiles.toml under
    /// the workspace root).
    #[arg(long, value_name = "FILE")]
    pub profiles: Option<PathBuf>,
    /// Where to write the observation (default: stdout).
    #[arg(long, value_name = "FILE")]
    pub out: Option<PathBuf>,
}

/// `cellgov ps3 unlock`
#[derive(Debug, Clone, clap::Args)]
pub(crate) struct Ps3UnlockArgs {
    /// The console (default: CELLGOV_PS3_HOST).
    #[arg(long, value_name = "HOST")]
    pub host: Option<String>,
}
