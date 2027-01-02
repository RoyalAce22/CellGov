//! `cellgov dev ref facts list`.

use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::parse::{Globals, GlobalsRead, ReadsGlobals};
use crate::cli::reference::Examples;
use crate::commands::dev::reference::query;

pub(super) const EXAMPLES: Examples = Examples {
    path: "dev ref facts list",
    lines: &["cellgov dev ref facts list --tag unit:ppu --image lv1 --fw 4.93"],
};

/// `cellgov dev ref facts list`
#[derive(Debug, clap::Args)]
#[command(after_help = query::EXIT_CODES)]
pub(crate) struct ListArgs {
    /// Select facts with this tag.
    #[arg(long)]
    pub tag: Option<String>,
    /// Select facts about this image.
    #[arg(long)]
    pub image: Option<String>,
    /// Select one firmware version.
    #[arg(long)]
    pub fw: Option<String>,
    /// Include withdrawn facts.
    #[arg(long)]
    pub all: bool,
}

impl ReadsGlobals for ListArgs {
    fn globals_read(&self) -> GlobalsRead {
        query::GLOBALS_READ
    }
}

pub(super) fn run(args: &ListArgs, globals: &Globals) -> Result<CommandExitCode, CommandError> {
    query::run(globals, |db| {
        db.facts(
            args.tag.as_deref(),
            args.image.as_deref(),
            args.fw.as_deref(),
            args.all,
        )
    })
}
