//! `cellgov dev ref facts edit`.

use std::path::PathBuf;

use cellgov_facts_archive::{Change, FactEdit};

use super::input::{citations, evidence, one_line, refuse_stdin_twice};
use super::notes::{SHELL_NOTE, TABLES_NOTE};
use super::tables::{self, FactTablesError};
use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::parse::{Globals, GlobalsRead, ReadsGlobals};
use crate::cli::reference::Examples;
use crate::commands::dev::reference::query;

pub(super) const EXAMPLES: Examples = Examples {
    path: "dev ref facts edit",
    lines: &[
        "cellgov dev ref facts edit lv1.area.call.check_order --text-file text.txt",
        "cellgov dev ref facts edit lv1.area.call.check_order --cite-file sources.txt --remove-tag unit:ppu",
    ],
};

/// `cellgov dev ref facts edit`
#[derive(Debug, clap::Args)]
#[command(after_help = format!("{SHELL_NOTE}\n\n{TABLES_NOTE}"))]
#[command(group(clap::ArgGroup::new("change").required(true).multiple(true).args([
    "text", "text_file", "evidence", "cite", "cite_file", "remove_cite", "tag", "remove_tag",
    "fw", "image", "address", "replaced_by",
])))]
pub(crate) struct EditArgs {
    /// The id of the fact.
    pub id: String,
    /// The new text, one sentence in the present tense.
    #[arg(long, conflicts_with = "text_file")]
    pub text: Option<String>,
    /// Read the new text from a file of one line, or from standard input (-).
    #[arg(long, value_name = "FILE")]
    pub text_file: Option<PathBuf>,
    /// The kind of source that the fact rests on.
    #[arg(long, value_parser = evidence())]
    pub evidence: Option<String>,
    /// Add a source. A stated fact becomes current. Repeat the option for each source.
    #[arg(long, value_name = "CITATION")]
    pub cite: Vec<String>,
    /// Add sources from a file, one on each line, or from standard input (-).
    #[arg(long, value_name = "FILE")]
    pub cite_file: Option<PathBuf>,
    /// Remove a source, written whole. Repeat the option for each source.
    #[arg(long, value_name = "CITATION")]
    pub remove_cite: Vec<String>,
    /// Add a tag of `tag.tsv`. Repeat the option for each tag.
    #[arg(long)]
    pub tag: Vec<String>,
    /// Remove a tag from the fact. Repeat the option for each tag.
    #[arg(long, value_name = "TAG")]
    pub remove_tag: Vec<String>,
    /// The firmware version, or `none`.
    #[arg(long)]
    pub fw: Option<String>,
    /// The firmware image, or `none`.
    #[arg(long)]
    pub image: Option<String>,
    /// The address or range in lowercase hex, or `none`.
    #[arg(long)]
    pub address: Option<String>,
    /// Another live replacement for a fact that is already withdrawn.
    #[arg(long, value_name = "ID")]
    pub replaced_by: Option<String>,
}

impl ReadsGlobals for EditArgs {
    fn globals_read(&self) -> GlobalsRead {
        query::GLOBALS_READ
    }
}

pub(super) fn run(args: &EditArgs, globals: &Globals) -> Result<CommandExitCode, CommandError> {
    let change = Change::Edit {
        id: args.id.clone(),
        edit: fact_edit(args)?,
    };
    query::print(&tables::apply(query::reference_dir(), &change)?, globals)
}

fn fact_edit(args: &EditArgs) -> Result<FactEdit, FactTablesError> {
    refuse_stdin_twice(&[&args.text_file, &args.cite_file])?;
    Ok(FactEdit {
        fw: args.fw.clone(),
        image: args.image.clone(),
        address: args.address.clone(),
        evidence: args.evidence.clone(),
        replaced_by: args.replaced_by.clone(),
        text: one_line(args.text.as_ref(), args.text_file.as_deref())?,
        remove_citations: args.remove_cite.clone(),
        add_citations: citations(&args.cite, args.cite_file.as_deref())?,
        remove_tags: args.remove_tag.clone(),
        add_tags: args.tag.clone(),
    })
}
