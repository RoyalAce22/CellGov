//! Arguments for the shared reference database.

use super::globals::{GlobalsRead, ReadsGlobals};
use super::ref_facts::FactTableCommand;
use super::value;
use crate::cli::args::CliArgError;

const REF_EXIT_CODES: &str = "Exit codes particular to this command:
  141  stdout was closed by a downstream reader";

#[derive(Debug, clap::Subcommand)]
pub(crate) enum RefCommand {
    /// Inspect LV1 hypercalls and repository nodes.
    #[command(subcommand)]
    Lv1(Lv1),
    /// Inspect LV2 syscall slots and firmware releases.
    #[command(subcommand)]
    Lv2(Lv2),
    /// Look up, add and change facts and their sources.
    #[command(subcommand)]
    Facts(FactCommand),
    /// Run one read-only SQL statement. Quote the query to preserve spaces and shell punctuation.
    #[command(after_help = REF_EXIT_CODES)]
    Sql {
        /// A query over the archives and their shared ref_key table.
        #[arg(required = true, num_args = 1..)]
        query: Vec<String>,
    },
}

impl ReadsGlobals for RefCommand {
    fn globals_read(&self) -> GlobalsRead {
        match self {
            Self::Lv1(_) | Self::Lv2(_) | Self::Facts(_) | Self::Sql { .. } => GlobalsRead {
                vfs_root: false,
                format: true,
                quiet: false,
                verbose: false,
                force_ansi: false,
            },
        }
    }
}

#[derive(Debug, clap::Subcommand)]
pub(crate) enum Lv1 {
    /// List hypercalls or repository nodes.
    #[command(after_help = REF_EXIT_CODES)]
    List {
        /// List repository nodes.
        #[arg(long, conflicts_with = "state")]
        repository: bool,
        /// Select one firmware version.
        #[arg(long)]
        fw: Option<String>,
        /// Select hypercalls by state.
        #[arg(long, value_parser = clap::builder::PossibleValuesParser::new(cellgov_lv1_archive::HYPERCALL_STATES.iter().copied()))]
        state: Option<String>,
    },
    /// Show a hypercall and its sites or a repository node and its reads.
    #[command(after_help = REF_EXIT_CODES)]
    Show {
        /// A hypercall number or name, or a node path with --repository.
        key: String,
        /// Look up a repository node.
        #[arg(long)]
        repository: bool,
    },
    /// Find kernel sites and repository records by address or firmware.
    #[command(after_help = REF_EXIT_CODES)]
    Find {
        /// A hex address with or without the kernel high bit.
        #[arg(required_unless_present = "fw", value_parser = value::hex_u64)]
        address: Option<u64>,
        /// Select one firmware version.
        #[arg(long)]
        fw: Option<String>,
    },
}

#[derive(Debug, clap::Subcommand)]
pub(crate) enum Lv2 {
    /// List syscall slots, firmware releases or PUPs.
    #[command(after_help = REF_EXIT_CODES)]
    List {
        /// List firmware releases.
        #[arg(long, conflicts_with_all = ["pups", "fidelity"])]
        firmware: bool,
        /// List PlayStation Update Packages.
        #[arg(long, conflicts_with = "fidelity")]
        pups: bool,
        /// Select one firmware version.
        #[arg(long)]
        fw: Option<String>,
        /// Select syscall slots by fidelity.
        #[arg(long, value_parser = clap::builder::PossibleValuesParser::new(cellgov_lv2_archive::FIDELITY_LABELS.iter().copied()))]
        fidelity: Option<String>,
    },
    /// Show a slot's behaviour and fidelity with each firmware's census row.
    #[command(after_help = REF_EXIT_CODES)]
    Show {
        /// A decimal syscall slot number or a name from the archive.
        key: String,
    },
    /// Find slots by name or firmware.
    #[command(after_help = REF_EXIT_CODES)]
    Find {
        /// Part of a syscall name. The search ignores ASCII case.
        #[arg(required_unless_present = "fw")]
        fragment: Option<String>,
        /// Select one firmware version.
        #[arg(long)]
        fw: Option<String>,
    },
}

#[derive(Debug, clap::Subcommand)]
pub(crate) enum FactCommand {
    #[command(flatten)]
    Query(FactQuery),
    #[command(flatten)]
    Table(FactTableCommand),
}

#[derive(Debug, clap::Subcommand)]
pub(crate) enum FactQuery {
    /// List facts that match all supplied filters.
    #[command(after_help = REF_EXIT_CODES)]
    List {
        /// Select facts with this tag.
        #[arg(long)]
        tag: Option<String>,
        /// Select facts about this image.
        #[arg(long)]
        image: Option<String>,
        /// Select one firmware version.
        #[arg(long)]
        fw: Option<String>,
        /// Include withdrawn facts.
        #[arg(long)]
        all: bool,
    },
    /// Show a fact with its citations, tags and replacement.
    #[command(after_help = REF_EXIT_CODES)]
    Show {
        /// The fact id.
        id: String,
        /// Include withdrawn facts.
        #[arg(long)]
        all: bool,
    },
    /// Find facts at an address or overlapping an inclusive address range.
    #[command(after_help = REF_EXIT_CODES)]
    Find {
        /// A hex address or a range such as 0x100-0x180.
        #[arg(value_parser = interval)]
        address: (u64, u64),
        /// Include withdrawn facts.
        #[arg(long)]
        all: bool,
    },
}

fn interval(text: &str) -> Result<(u64, u64), CliArgError> {
    let (lo, hi) = text.split_once('-').unwrap_or((text, text));
    let (lo, hi) = (value::hex_u64(lo)?, value::hex_u64(hi)?);
    if hi < lo || (hi ^ lo) & cellgov_ref_db::KERNEL_BASE != 0 {
        return Err(CliArgError::InvalidReferenceRange);
    }
    Ok((lo, hi))
}
