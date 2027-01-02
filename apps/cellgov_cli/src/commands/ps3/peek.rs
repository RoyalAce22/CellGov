//! `cellgov ps3 peek`.

use std::path::PathBuf;

use runner_ps3::cli::{Command as RunnerCommand, Verb};

use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::parse::{Globals, GlobalsRead, Reads, ReadsGlobals};
use crate::cli::reference::Examples;

use super::runner::{self, RunnerVerb, EXIT_CODES};

pub(super) const EXAMPLES: Examples = Examples {
    path: "ps3 peek",
    lines: &["cellgov ps3 peek --space lv1 --width 1 --address 0x374000 --out gate.tsv"],
};

/// `cellgov ps3 peek`
#[derive(Debug, Clone, clap::Args)]
#[command(after_help = EXIT_CODES)]
pub(crate) struct PeekArgs {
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

/// Addresses from a single `--address` value.
/// The alias hides the `Vec` from clap, which reads a `Vec` field as a repeated flag.
pub(crate) type AddressList = Vec<u64>;

impl ReadsGlobals for PeekArgs {
    fn globals_read(&self) -> GlobalsRead {
        GlobalsRead {
            vfs_root: Reads::No,
            format: Reads::Yes,
            quiet: Reads::No,
            verbose: Reads::No,
            force_ansi: Reads::No,
        }
    }
}

impl RunnerVerb for PeekArgs {
    fn set(&self, out: &mut RunnerCommand) {
        out.verb = Some(Verb::Peek);
        out.host = self.host.clone();
        out.space = Some(self.space);
        out.width = Some(self.width);
        out.addresses = Some(self.address.clone());
        out.reads = self.reads;
        out.out = self.out.clone();
    }
}

pub(super) fn run(args: &PeekArgs, globals: &Globals) -> Result<CommandExitCode, CommandError> {
    runner::execute(args, globals)
}
