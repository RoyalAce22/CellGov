//! Arguments for the commands that check and change the facts tables.

use std::path::PathBuf;

const SHELL_NOTE: &str = "Shell quoting:
  Fact text and citations hold backticks, quotes and spaces. A file or
  standard input (-) carries them unchanged in every shell. One option of a
  command can read standard input. A single-quoted argument also works, if
  the text has no single or double quote.

Git Bash:
cellgov dev ref facts add ID --evidence disasm --cite 'CITATION' --text-file - <<'EOF'
The handler's `r3` check runs first.
EOF

PowerShell:
@'
The handler's `r3` check runs first.
'@ | cellgov dev ref facts add ID --evidence disasm --cite 'CITATION' --text-file -";

const TABLES_NOTE: &str =
    "Run the command from the workspace root. It checks every row rule before it
writes, and a refused change writes no file. It does not resolve a citation
tag: the citation guard (cellgov_testkit, citation_guard) does. See
docs/reference/facts/README.md for the rules of a row.

Exit codes particular to this command:
  141  stdout was closed by a downstream reader";

const WITHDRAW_NOTE: &str =
    "The row and its citations stay. Earlier withdrawn rows that name the fact as
their replacement then name the live one. A `Facts:` line in code that names
the withdrawn id fails the facts line guard. Name the replacement there.";

#[derive(Debug, clap::Subcommand)]
pub(crate) enum FactTableCommand {
    /// Add one fact with its citations and tags to the text tables.
    #[command(after_help = format!("{SHELL_NOTE}\n\n{TABLES_NOTE}"))]
    Add(Box<FactAddArgs>),
    /// Change the text, the columns, the citations or the tags of a fact.
    #[command(after_help = format!("{SHELL_NOTE}\n\n{TABLES_NOTE}"))]
    Edit(Box<FactEditArgs>),
    /// Mark a wrong fact as withdrawn and name the live fact that replaces it.
    #[command(after_help = format!("{WITHDRAW_NOTE}\n\n{TABLES_NOTE}"))]
    Withdraw {
        /// The id of the wrong fact.
        id: String,
        /// The id of the live fact that replaces it.
        #[arg(long, value_name = "ID")]
        replaced_by: String,
    },
    /// Add a tag that facts can then use.
    #[command(subcommand)]
    Tag(FactTagCommand),
    /// Check every row rule of the text tables.
    #[command(after_help = TABLES_NOTE)]
    Check,
}

#[derive(Debug, clap::Subcommand)]
pub(crate) enum FactTagCommand {
    /// Add one tag with its description.
    #[command(after_help = TABLES_NOTE)]
    Add {
        /// The tag, such as `topic:time_base`.
        tag: String,
        /// What the tag stands for.
        #[arg(
            long,
            value_name = "TEXT",
            required_unless_present = "description_file"
        )]
        description: Option<String>,
        /// Read the description from a file of one line, or from standard input (-).
        #[arg(long, value_name = "FILE", conflicts_with = "description")]
        description_file: Option<PathBuf>,
    },
}

fn evidence() -> clap::builder::PossibleValuesParser {
    clap::builder::PossibleValuesParser::new(cellgov_facts_archive::EVIDENCE.iter().copied())
}

/// `cellgov dev ref facts add`
#[derive(Debug, clap::Args)]
pub(crate) struct FactAddArgs {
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

/// `cellgov dev ref facts edit`
#[derive(Debug, clap::Args)]
#[command(group(clap::ArgGroup::new("change").required(true).multiple(true).args([
    "text", "text_file", "evidence", "cite", "cite_file", "remove_cite", "tag", "remove_tag",
    "fw", "image", "address", "replaced_by",
])))]
pub(crate) struct FactEditArgs {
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
