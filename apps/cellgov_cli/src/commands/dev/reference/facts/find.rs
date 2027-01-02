//! `cellgov dev ref facts find`.

use crate::cli::args::CliArgError;
use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::parse::value;
use crate::cli::parse::{Globals, GlobalsRead, ReadsGlobals};
use crate::cli::reference::Examples;
use crate::commands::dev::reference::query;

pub(super) const EXAMPLES: Examples = Examples {
    path: "dev ref facts find",
    lines: &[
        "cellgov dev ref facts find 0x2c47a4",
        "cellgov dev ref facts find 0x2c47ac-0x2c47bc",
    ],
};

/// `cellgov dev ref facts find`
#[derive(Debug, clap::Args)]
#[command(after_help = query::EXIT_CODES)]
pub(crate) struct FindArgs {
    /// A hex address or a range such as 0x100-0x180.
    #[arg(value_parser = interval)]
    pub address: (u64, u64),
    /// Include withdrawn facts.
    #[arg(long)]
    pub all: bool,
}

impl ReadsGlobals for FindArgs {
    fn globals_read(&self) -> GlobalsRead {
        query::GLOBALS_READ
    }
}

fn interval(text: &str) -> Result<(u64, u64), CliArgError> {
    let (lo, hi) = text.split_once('-').unwrap_or((text, text));
    let (lo, hi) = (value::hex_u64(lo)?, value::hex_u64(hi)?);
    if hi < lo || (hi ^ lo) & cellgov_ref_db::KERNEL_BASE != 0 {
        return Err(CliArgError::InvalidReferenceRange);
    }
    Ok((lo, hi))
}

pub(super) fn run(args: &FindArgs, globals: &Globals) -> Result<CommandExitCode, CommandError> {
    let (lo, hi) = args.address;
    query::run(globals, |db| db.find_facts(lo, hi, args.all))
}
