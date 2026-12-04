//! The runner's one error type and the exit code each class maps to.

use std::path::{Path, PathBuf};

use cellgov_observation::console_profile::ConsoleProfileError;
use cellgov_observation::hardware_capture::HardwareCaptureError;
use cellgov_observation::manifest::ManifestError;
use cellgov_observation::micro_suite::SuiteError;

use crate::console::ConsoleError;
use crate::lease::LeaseError;
use crate::ledger::LedgerError;
use crate::load::LoadError;
use crate::peek::PeekError;
use crate::queue::QueueError;

/// Process exit codes, one per failure class.
///
/// A script that drives the runner reads the class from the code alone;
/// the message names the particular.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::VariantArray)]
#[repr(i32)]
pub enum ExitCode {
    /// Every verb ran to completion.
    Ok = 0,
    /// The command line did not parse, or named an input that is missing
    /// or unreadable.
    Usage = 1,
    /// The runner refused before changing the console, for one of these:
    ///
    /// - a lease;
    /// - a stale result;
    /// - a profile mismatch;
    /// - an existing output directory;
    /// - a hot console;
    /// - a full `/dev_hdd0`;
    /// - a probe whose PPU relink holds a UART or gamepad call number;
    /// - a run or fetch of a test that is not the deployed one;
    /// - a wait in the console queue that ran out;
    /// - a peek of a range the crash ledger lists;
    /// - an lv1 peek of a page not wholly below the recorded end of lv1
    ///   RAM, or any lv1 peek while no capture records that end.
    Refused = 2,
    /// The console did not answer as the protocol requires, or is down.
    Transport = 3,
    /// The test did not leave its result within the manifest's budget.
    Timeout = 4,
    /// The fetched bytes are not one whole CGOV frame.
    Frame = 5,
    /// The capture succeeded but the runner could not restore the console.
    Cleanup = 6,
    /// The runner could not write its own output or the console queue's
    /// files on this machine, or the host clock is unusable.
    Local = 7,
}

impl ExitCode {
    /// The process exit status.
    pub fn code(self) -> i32 {
        self as i32
    }
}

/// Why a runner verb failed.
#[derive(Debug, thiserror::Error)]
pub enum RunnerPs3Error {
    /// The command line did not parse.
    #[error("usage: {0}")]
    Usage(String),
    /// An input file the verb names cannot be read.
    #[error("read {path}: {source}")]
    LocalRead {
        /// The file.
        path: PathBuf,
        /// The I/O error.
        #[source]
        source: std::io::Error,
    },
    /// The verb could not write one of its output files.
    #[error("write {path}: {source}")]
    LocalWrite {
        /// The file or directory.
        path: PathBuf,
        /// The I/O error.
        #[source]
        source: std::io::Error,
    },
    /// The host clock reads before 1970, so the capture has no honest
    /// timestamp.
    #[error("the host clock reads before 1970; set it before capturing")]
    HostClock,
    /// The microtest directory is not two levels under a suite, so the
    /// shared build inputs that its provenance record names are absent.
    #[error(
        "microtest {test_dir}: no shared build inputs at {common}; a microtest sits at \
         <suite>/<subsystem>/<ID>/ beside <suite>/support/common"
    )]
    NoSharedInputs {
        /// The microtest directory.
        test_dir: PathBuf,
        /// Where the common directory should be.
        common: PathBuf,
    },
    /// The manifest a verb names does not load.
    #[error("manifest: {0}")]
    Manifest(#[from] ManifestError),
    /// The microtest a verb names is not found in the suite.
    #[error("{0}")]
    Suite(#[from] SuiteError),
    /// A committed capture does not load.
    #[error("committed capture: {0}")]
    Capture(#[from] HardwareCaptureError),
    /// A record the runner writes did not serialize.
    #[error("serialize: {0}")]
    Serialize(#[from] serde_json::Error),
    /// The runner refused before changing the console; the message names
    /// the command that clears it.
    #[error("refused: {reason}; clear it with `{clear_with}`")]
    Refused {
        /// What stands in the way.
        reason: String,
        /// The command that removes it.
        clear_with: String,
    },
    /// Another run holds the console, or the console did not take or
    /// remove the lease.
    #[error("lease: {0}")]
    Lease(#[from] LeaseError),
    /// The console's identity is not established; the message names the
    /// field and what states it.
    #[error("console: {0}")]
    Console(#[from] ConsoleError),
    /// The profiles file did not load, or the console failed the claimed
    /// profile; the message names the profile to claim instead or the
    /// file to add one to.
    #[error("profile: {0}")]
    Profile(#[from] ConsoleProfileError),
    /// The thermal and capacity interlock refused: the console is hot,
    /// `/dev_hdd0` is full, or the page does not state a reading.
    #[error("load: {0}")]
    Load(#[from] LoadError),
    /// The console did not answer as the protocol requires.
    #[error("transport: {0}")]
    Transport(#[from] crate::transport::TransportError),
    /// The turn in the console queue did not come, the console is down,
    /// or the queue's files do not serve.
    #[error("queue: {0}")]
    Queue(#[from] QueueError),
    /// The crash ledger's stop list did not load, or refused a peek.
    #[error("crash ledger: {0}")]
    Ledger(#[from] LedgerError),
    /// A peek page did not give its bytes.
    #[error("peek: {0}")]
    Peek(#[from] PeekError),
    /// The result did not appear within the budget.
    #[error("timeout: no result at {result_path} after {timeout_ms} ms")]
    Timeout {
        /// Where the test writes its frame.
        result_path: String,
        /// The manifest's budget.
        timeout_ms: u64,
    },
    /// The test wrote its result but did not exit to the XMB within the
    /// budget; the runner neither fetches nor cleans up under a running
    /// title.
    #[error(
        "timeout: the console was not back at the XMB {timeout_ms} ms after the result appeared; \
         exit the title (webMAN /xmb.ps3$exit, or the controller) and run cleanup"
    )]
    StillRunning {
        /// The manifest's budget.
        timeout_ms: u64,
    },
    /// The start request answered, but the console never left the XMB:
    /// no title started.
    #[error(
        "timeout: the console was still at the XMB {timeout_ms} ms after the start request; \
         no title started"
    )]
    NotStarted {
        /// The manifest's budget.
        timeout_ms: u64,
    },
    /// The fetched bytes are not one whole CGOV frame.
    #[error("frame: {0}")]
    Frame(String),
    /// The probe's PPU relink, or a PPU program it carries as a sibling,
    /// holds a syscall number no probe sends.
    #[error(
        "refused: {elf} holds syscall number {number} at file offset 0x{offset:08x}; the UART \
         initialize, receive and send calls and sys_gamepad_ycon_if are settled only by passive \
         capture, never by a probe"
    )]
    PassiveOnlySyscall {
        /// The PPU program.
        elf: PathBuf,
        /// The syscall number.
        number: u64,
        /// The file offset of the `li` or data word that holds it.
        offset: u64,
    },
    /// A PPU program of the probe is not an ELF the passive-only scan
    /// reads, so the runner cannot scan it.
    #[error(
        "refused: {elf} is not a big-endian ELF64 whose program headers lie in the file; rebuild \
         the probe"
    )]
    UnscannableElf {
        /// The PPU program.
        elf: PathBuf,
    },
    /// A sibling is a SELF, which the passive-only scan cannot read, and
    /// no plain ELF of the same program sits beside it.
    #[error(
        "refused: {sibling} is a SELF and {elf} is missing, so its PPU code cannot be scanned; \
         rebuild the probe"
    )]
    SelfWithoutElf {
        /// The SELF sibling.
        sibling: PathBuf,
        /// Where its plain ELF should be.
        elf: PathBuf,
    },
    /// A `run` or `fetch` named a test that is not the deployed one.
    #[error(
        "refused: {game_dir} holds {}, not {named}; clear it with `{clear_with}`",
        deployed_text(deployed.as_deref())
    )]
    TestNotDeployed {
        /// The game directory of the named test's appid.
        game_dir: String,
        /// The test the command names.
        named: String,
        /// The test the game directory names, or `None` when it names no
        /// test.
        deployed: Option<String>,
        /// The commands that deploy the named test.
        clear_with: String,
    },
    /// Cleanup after a capture left something on the console.
    #[error("cleanup: {remaining} remains on the console")]
    Cleanup {
        /// What the runner could not remove.
        remaining: String,
    },
}

impl RunnerPs3Error {
    /// The exit code for this error's class.
    pub fn exit_code(&self) -> ExitCode {
        match self {
            Self::Usage(_)
            | Self::LocalRead { .. }
            | Self::NoSharedInputs { .. }
            | Self::Manifest(_)
            | Self::Suite(_)
            | Self::Capture(_)
            | Self::Console(ConsoleError::OperatorMissing { .. }) => ExitCode::Usage,
            Self::LocalWrite { .. }
            | Self::HostClock
            | Self::Serialize(_)
            | Self::Queue(QueueError::Io { .. } | QueueError::GuardBusy { .. }) => ExitCode::Local,
            Self::Ledger(
                LedgerError::Io { .. }
                | LedgerError::Malformed { .. }
                | LedgerError::Suite(_)
                | LedgerError::UndeclaredSpace { .. }
                | LedgerError::Disagree { .. },
            ) => ExitCode::Usage,
            Self::Queue(QueueError::Timeout { .. })
            | Self::Ledger(
                LedgerError::Listed { .. }
                | LedgerError::NoLv1Bound { .. }
                | LedgerError::OutsideLv1Ram { .. },
            ) => ExitCode::Refused,
            Self::Queue(QueueError::ConsoleDown { .. }) | Self::Peek(_) => ExitCode::Transport,
            Self::Refused { .. }
            | Self::PassiveOnlySyscall { .. }
            | Self::UnscannableElf { .. }
            | Self::SelfWithoutElf { .. }
            | Self::TestNotDeployed { .. }
            | Self::Lease(LeaseError::Held { .. })
            | Self::Console(ConsoleError::Contradiction { .. }) => ExitCode::Refused,
            Self::Console(ConsoleError::PageMissing { .. }) => ExitCode::Transport,
            Self::Profile(
                ConsoleProfileError::Mismatch { .. } | ConsoleProfileError::UnknownProfile { .. },
            ) => ExitCode::Refused,
            Self::Profile(
                ConsoleProfileError::Io { .. }
                | ConsoleProfileError::Parse(_)
                | ConsoleProfileError::UnknownReference(_)
                | ConsoleProfileError::NoModels(_)
                | ConsoleProfileError::LoadLimits(_),
            ) => ExitCode::Usage,
            Self::Load(
                LoadError::Hot { .. } | LoadError::StillHot { .. } | LoadError::Full { .. },
            ) => ExitCode::Refused,
            Self::Transport(_)
            | Self::Lease(LeaseError::Transport(_))
            | Self::Load(LoadError::Unstated(_)) => ExitCode::Transport,
            Self::Timeout { .. } | Self::StillRunning { .. } | Self::NotStarted { .. } => {
                ExitCode::Timeout
            }
            Self::Frame(_) => ExitCode::Frame,
            Self::Cleanup { .. } => ExitCode::Cleanup,
        }
    }
}

/// Write `bytes` to the local file at `path`.
///
/// # Errors
///
/// [`RunnerPs3Error::LocalWrite`] when the write fails.
pub(crate) fn write_local(path: &Path, bytes: &[u8]) -> Result<(), RunnerPs3Error> {
    std::fs::write(path, bytes).map_err(|source| RunnerPs3Error::LocalWrite {
        path: path.to_path_buf(),
        source,
    })
}

/// What a game directory holds, as [`RunnerPs3Error::TestNotDeployed`]
/// names it.
fn deployed_text(deployed: Option<&str>) -> String {
    match deployed {
        Some(test) => format!("the deploy of {test}"),
        None => "no record of a deployed test".to_string(),
    }
}

#[cfg(test)]
#[path = "tests/error_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/write_local_tests.rs"]
mod write_local_tests;
