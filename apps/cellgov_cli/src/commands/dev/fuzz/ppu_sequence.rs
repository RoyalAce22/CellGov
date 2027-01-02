//! `cellgov dev fuzz ppu-sequence`.

use clap::Args;

use cellgov_fuzz::FuzzTarget;

use super::campaign::{run_campaign, FuzzCampaignArgs, CAMPAIGN_EXIT_CODES};
use super::error::FuzzCliError;
use crate::cli::exit::CommandExitCode;
use crate::cli::parse::{Globals, GlobalsRead, ReadsGlobals};
use crate::cli::reference::Examples;

pub(super) const EXAMPLES: Examples = Examples {
    path: "dev fuzz ppu-sequence",
    lines: &["cellgov dev fuzz ppu-sequence --seed 7 --count 100 --sequence-words 16"],
};

/// `cellgov dev fuzz ppu-sequence`
#[derive(Debug, Args)]
#[command(after_help = CAMPAIGN_EXIT_CODES)]
pub(crate) struct FuzzPpuSequenceArgs {
    #[command(flatten)]
    pub campaign: FuzzCampaignArgs,
}

impl ReadsGlobals for FuzzPpuSequenceArgs {
    fn globals_read(&self) -> GlobalsRead {
        self.campaign.globals_read()
    }
}

pub(super) fn run(
    args: &FuzzPpuSequenceArgs,
    globals: &Globals,
) -> Result<CommandExitCode, FuzzCliError> {
    run_campaign(&args.campaign, FuzzTarget::PpuSequence, globals.render())
}
