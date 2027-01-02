//! `cellgov dev fuzz spu-instruction`.

use clap::Args;

use cellgov_fuzz::FuzzTarget;

use super::campaign::{run_campaign, FuzzCampaignArgs, CAMPAIGN_EXIT_CODES};
use super::error::FuzzCliError;
use crate::cli::exit::CommandExitCode;
use crate::cli::parse::{Globals, GlobalsRead, ReadsGlobals};
use crate::cli::reference::Examples;

pub(super) const EXAMPLES: Examples = Examples {
    path: "dev fuzz spu-instruction",
    lines: &["cellgov dev fuzz spu-instruction --seed 7 --count 1000"],
};

/// `cellgov dev fuzz spu-instruction`
#[derive(Debug, Args)]
#[command(after_help = CAMPAIGN_EXIT_CODES)]
pub(crate) struct FuzzSpuInstructionArgs {
    #[command(flatten)]
    pub campaign: FuzzCampaignArgs,
}

impl ReadsGlobals for FuzzSpuInstructionArgs {
    fn globals_read(&self) -> GlobalsRead {
        self.campaign.globals_read()
    }
}

pub(super) fn run(
    args: &FuzzSpuInstructionArgs,
    globals: &Globals,
) -> Result<CommandExitCode, FuzzCliError> {
    run_campaign(&args.campaign, FuzzTarget::SpuInstruction, globals.render())
}
