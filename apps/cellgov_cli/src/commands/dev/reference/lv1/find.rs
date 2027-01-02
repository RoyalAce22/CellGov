//! `cellgov dev ref lv1 find`.

use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::parse::value;
use crate::cli::parse::{Globals, GlobalsRead, ReadsGlobals};
use crate::cli::reference::Examples;
use crate::commands::dev::reference::query;

pub(super) const EXAMPLES: Examples = Examples {
    path: "dev ref lv1 find",
    lines: &["cellgov dev ref lv1 find 0x27fee4 --fw 3.21"],
};

/// `cellgov dev ref lv1 find`
#[derive(Debug, clap::Args)]
#[command(after_help = query::EXIT_CODES)]
pub(crate) struct FindArgs {
    /// A hex address with or without the kernel high bit.
    #[arg(required_unless_present = "fw", value_parser = value::hex_u64)]
    pub address: Option<u64>,
    /// Select one firmware version.
    #[arg(long)]
    pub fw: Option<String>,
}

impl ReadsGlobals for FindArgs {
    fn globals_read(&self) -> GlobalsRead {
        query::GLOBALS_READ
    }
}

pub(super) fn run(args: &FindArgs, globals: &Globals) -> Result<CommandExitCode, CommandError> {
    query::run(globals, |db| db.find_lv1(args.address, args.fw.as_deref()))
}
