//! `cellgov dev ref facts add`.

use std::path::PathBuf;

use cellgov_archive::NONE;
use cellgov_facts_archive::{Change, NewFact};

use super::input::{citations, evidence, one_line, refuse_stdin_twice};
use super::notes::{SHELL_NOTE, TABLES_NOTE};
use super::tables::{self, FactTablesError};
use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::parse::{Globals, GlobalsRead, ReadsGlobals};
use crate::cli::reference::Examples;
use crate::commands::dev::reference::query;

pub(super) const EXAMPLES: Examples = Examples {
    path: "dev ref facts add",
    lines: &[
        "cellgov dev ref facts add lv1.area.call.check_order --text-file text.txt --evidence disasm --fw 4.93 --image lv1 --address 0x2ea35c --cite-file sources.txt --tag image:lv1",
        "cellgov dev ref facts add hw.area.unread_value --text-file text.txt --evidence capture --stated",
    ],
};

/// `cellgov dev ref facts add`
#[derive(Debug, clap::Args)]
#[command(after_help = format!("{SHELL_NOTE}\n\n{TABLES_NOTE}"))]
pub(crate) struct AddArgs {
    /// The new fact's id: lowercase words of letters, digits and `_`, joined by `.`.
    pub id: String,
    /// The fact, one sentence in the present tense.
    #[arg(long, required_unless_present = "text_file")]
    pub text: Option<String>,
    /// Read the fact from a file of one line, or from standard input (-).
    #[arg(long, value_name = "FILE", conflicts_with = "text")]
    pub text_file: Option<PathBuf>,
    /// The kind of source that the fact rests on.
    #[arg(long, value_parser = evidence())]
    pub evidence: String,
    /// One source of the fact, written whole. Repeat the option for each source.
    #[arg(long, value_name = "CITATION", required_unless_present_any = ["cite_file", "stated"])]
    pub cite: Vec<String>,
    /// Read sources from a file, one on each line, or from standard input (-).
    #[arg(long, value_name = "FILE")]
    pub cite_file: Option<PathBuf>,
    /// Record a fact that has no source yet. Its status is `stated`.
    #[arg(long, conflicts_with_all = ["cite", "cite_file"])]
    pub stated: bool,
    /// A tag of `tag.tsv`. Repeat the option for each tag.
    #[arg(long)]
    pub tag: Vec<String>,
    /// The firmware version that the fact was read on.
    #[arg(long)]
    pub fw: Option<String>,
    /// The firmware image that the fact was read from, such as `lv1`.
    #[arg(long)]
    pub image: Option<String>,
    /// The address or range in the image, in lowercase hex. It needs --fw and --image.
    #[arg(long)]
    pub address: Option<String>,
}

impl ReadsGlobals for AddArgs {
    fn globals_read(&self) -> GlobalsRead {
        query::GLOBALS_READ
    }
}

pub(super) fn run(args: &AddArgs, globals: &Globals) -> Result<CommandExitCode, CommandError> {
    let change = Change::Add(new_fact(args)?);
    query::print(&tables::apply(query::reference_dir(), &change)?, globals)
}

fn new_fact(args: &AddArgs) -> Result<NewFact, FactTablesError> {
    refuse_stdin_twice(&[&args.text_file, &args.cite_file])?;
    let cell = |cell: &Option<String>| cell.clone().unwrap_or_else(|| NONE.to_string());
    Ok(NewFact {
        id: args.id.clone(),
        fw: cell(&args.fw),
        image: cell(&args.image),
        address: cell(&args.address),
        evidence: args.evidence.clone(),
        text: one_line(args.text.as_ref(), args.text_file.as_deref())?.unwrap_or_default(),
        citations: citations(&args.cite, args.cite_file.as_deref())?,
        tags: args.tag.clone(),
    })
}
