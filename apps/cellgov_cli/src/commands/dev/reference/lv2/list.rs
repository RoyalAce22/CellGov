//! `cellgov dev ref lv2 list`.

use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::parse::{Globals, GlobalsRead, ReadsGlobals};
use crate::cli::reference::Examples;
use crate::commands::dev::reference::query;

pub(super) const EXAMPLES: Examples = Examples {
    path: "dev ref lv2 list",
    lines: &[
        "cellgov dev ref lv2 list --fw 4.93 --fidelity modeled",
        "cellgov dev ref lv2 list --firmware",
        "cellgov dev ref lv2 list --pups",
    ],
};

/// `cellgov dev ref lv2 list`
#[derive(Debug, clap::Args)]
#[command(after_help = query::EXIT_CODES)]
pub(crate) struct ListArgs {
    /// List firmware releases.
    #[arg(long, conflicts_with_all = ["pups", "fidelity"])]
    pub firmware: bool,
    /// List PlayStation Update Packages.
    #[arg(long, conflicts_with = "fidelity")]
    pub pups: bool,
    /// Select one firmware version.
    #[arg(long)]
    pub fw: Option<String>,
    /// Select syscall slots by fidelity.
    #[arg(long, value_parser = clap::builder::PossibleValuesParser::new(cellgov_lv2_archive::FIDELITY_LABELS.iter().copied()))]
    pub fidelity: Option<String>,
}

impl ReadsGlobals for ListArgs {
    fn globals_read(&self) -> GlobalsRead {
        query::GLOBALS_READ
    }
}

pub(super) fn run(args: &ListArgs, globals: &Globals) -> Result<CommandExitCode, CommandError> {
    let fw = args.fw.as_deref();
    query::run(globals, |db| {
        if args.firmware {
            db.firmware(fw)
        } else if args.pups {
            db.pups(fw)
        } else {
            db.syscalls(fw, args.fidelity.as_deref(), None)
        }
    })
}
