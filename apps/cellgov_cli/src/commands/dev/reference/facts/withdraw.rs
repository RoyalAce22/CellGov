//! `cellgov dev ref facts withdraw`.

use cellgov_facts_archive::Change;

use super::notes::TABLES_NOTE;
use super::tables;
use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::parse::{Globals, GlobalsRead, ReadsGlobals};
use crate::cli::reference::Examples;
use crate::commands::dev::reference::query;

const WITHDRAW_NOTE: &str =
    "The row and its citations stay. Earlier withdrawn rows that name the fact as
their replacement then name the live one. A `Facts:` line in code that names
the withdrawn id fails the facts line guard. Name the replacement there.";

pub(super) const EXAMPLES: Examples = Examples {
    path: "dev ref facts withdraw",
    lines: &["cellgov dev ref facts withdraw lv1.area.call.check_order --replaced-by lv1.area.call.check_order_2"],
};

/// `cellgov dev ref facts withdraw`
#[derive(Debug, clap::Args)]
#[command(after_help = format!("{WITHDRAW_NOTE}\n\n{TABLES_NOTE}"))]
pub(crate) struct WithdrawArgs {
    /// The id of the wrong fact.
    pub id: String,
    /// The id of the live fact that replaces it.
    #[arg(long, value_name = "ID")]
    pub replaced_by: String,
}

impl ReadsGlobals for WithdrawArgs {
    fn globals_read(&self) -> GlobalsRead {
        query::GLOBALS_READ
    }
}

pub(super) fn run(args: &WithdrawArgs, globals: &Globals) -> Result<CommandExitCode, CommandError> {
    let change = Change::Withdraw {
        id: args.id.clone(),
        replaced_by: args.replaced_by.clone(),
    };
    query::print(&tables::apply(query::reference_dir(), &change)?, globals)
}
