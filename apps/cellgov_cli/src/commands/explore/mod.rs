//! `cellgov explore`: explore a scenario's schedule space.

mod micro;
mod report;
mod scenario;
mod title;

use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::parse::{Globals, GlobalsRead, ReadsGlobals};
use crate::cli::reference::Examples;

/// `cellgov explore`
#[derive(Debug, clap::Args)]
#[command(args_conflicts_with_subcommands = true, subcommand_negates_reqs = true)]
pub(crate) struct ExploreArgs {
    /// Scenario to explore.
    #[arg(value_name = "SCENARIO", required = true)]
    pub scenario: Option<String>,
    #[command(subcommand)]
    pub command: Option<ExploreCommand>,
}

/// `cellgov explore ...`
#[derive(Debug, clap::Subcommand)]
pub(crate) enum ExploreCommand {
    /// Explore an LV2-driven micro-test.
    Micro(micro::MicroArgs),
    /// Explore a window of a composed title boot.
    Title(Box<title::TitleArgs>),
}

pub(crate) const EXAMPLES: &[Examples] = &[scenario::EXAMPLES, micro::EXAMPLES, title::EXAMPLES];

impl ReadsGlobals for ExploreArgs {
    fn globals_read(&self) -> GlobalsRead {
        match &self.command {
            Some(ExploreCommand::Micro(args)) => args.globals_read(),
            Some(ExploreCommand::Title(args)) => args.globals_read(),
            None => scenario::GLOBALS_READ,
        }
    }
}

pub(super) fn run(args: &ExploreArgs, globals: &Globals) -> Result<CommandExitCode, CommandError> {
    match &args.command {
        Some(ExploreCommand::Micro(args)) => micro::run(args, globals),
        Some(ExploreCommand::Title(args)) => title::run(args, globals),
        None => scenario::run(args.scenario.as_deref(), globals),
    }
}
