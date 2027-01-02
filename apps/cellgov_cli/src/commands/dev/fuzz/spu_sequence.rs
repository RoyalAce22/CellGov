//! `cellgov dev fuzz spu-sequence`.

use clap::Args;

use cellgov_fuzz::FuzzTarget;

use super::campaign::{run_campaign, FuzzCampaignArgs, CAMPAIGN_EXIT_CODES};
use super::error::FuzzCliError;
use crate::cli::exit::CommandExitCode;
use crate::cli::parse::{Globals, GlobalsRead, ReadsGlobals};
use crate::cli::reference::Examples;

pub(super) const EXAMPLES: Examples = Examples {
    path: "dev fuzz spu-sequence",
    lines: &["cellgov dev fuzz spu-sequence --seed 7 --count 100 --sequence-words 16"],
};

/// `cellgov dev fuzz spu-sequence`
#[derive(Debug, Args)]
#[command(after_help = CAMPAIGN_EXIT_CODES)]
pub(crate) struct FuzzSpuSequenceArgs {
    #[command(flatten)]
    pub campaign: FuzzCampaignArgs,
}

impl ReadsGlobals for FuzzSpuSequenceArgs {
    fn globals_read(&self) -> GlobalsRead {
        self.campaign.globals_read()
    }
}

pub(super) fn run(
    args: &FuzzSpuSequenceArgs,
    globals: &Globals,
) -> Result<CommandExitCode, FuzzCliError> {
    run_campaign(&args.campaign, FuzzTarget::SpuSequence, globals.render())
}
