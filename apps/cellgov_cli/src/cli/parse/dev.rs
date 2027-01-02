//! `cellgov dev ...` -- maintainer tooling.

use std::path::PathBuf;

use super::boot::{BootLogArgs, BootSelection, GuestOutputArgs};
use super::fuzz::FuzzArgs;
use super::globals::{GlobalsRead, ReadsGlobals};
use super::value;
use crate::cli::args::CliArgError;
use crate::cli::self_load::SCE_INPUT_USAGE_NOTE;

/// The outcomes `dev disasm` has beyond the shared 0-5 contract.
const DISASM_EXIT_CODES: &str = "Exit codes particular to this command:
  20   at least one word decoded to no instruction
  141  stdout was closed by a downstream reader";

/// Caps a disassembly request at 65,536 instruction words (256 KiB).
pub(crate) const MAX_DISASM_COUNT: usize = 1 << 16;

/// `cellgov dev ...`
#[derive(Debug, clap::Subcommand)]
pub(crate) enum DevCommand {
    /// Query the archives under docs/reference from the workspace root.
    #[command(subcommand)]
    Ref(super::ref_db::RefCommand),
    /// Disassemble a guest ELF at a virtual address.
    Disasm(DisasmArgs),
    /// Disassemble an SPU image: an SPU ELF, one embedded in another
    /// file, or a raw local-store image.
    SpuDisasm(SpuDisasmArgs),
    /// Count the SPU instruction words of installed titles by mnemonic
    /// and decoder class.
    SpuCensus(SpuCensusArgs),
    /// Count the PPU instruction words of installed titles by
    /// architectural unit and by what CellGov does with each.
    PpuCensus(PpuCensusArgs),
    /// Regenerate `docs/reference/ppu/coverage.md` from the tracked PPU evidence.
    PpuCoverageGen(PpuCoverageGenArgs),
    /// Print a PRX or executable's import table.
    PrxImports(PrxImportsArgs),
    /// Print the OPD-derived function map for an ELF or PRX.
    Funcs(FuncsArgs),
    /// Locate the syscall dispatch table in a decrypted LV2 kernel.
    Lv2Discover(Lv2DiscoverArgs),
    /// Emit the LV2 census rows for one firmware version.
    Lv2Census(Lv2CensusArgs),
    /// Emit the LV1 hypercall site rows of one LV2 kernel.
    HypercallCensus(HypercallCensusArgs),
    /// Boot one LV2 kernel from its entry and emit its repository reads.
    RepositoryCensus(RepositoryCensusArgs),
    /// Decrypt one installed firmware's stored LV2 kernel.
    #[cfg(feature = "decrypt")]
    Lv2Extract(Lv2ExtractArgs),
    /// Extract the PPU syscall caller census from installed firmware.
    #[cfg(feature = "decrypt")]
    CallerCensus(CallerCensusArgs),
    /// Answer which HLE call wrote a guest address, from a trace.
    Rpcs3Attribute(Rpcs3AttributeArgs),
    /// Regenerate a title's cross-runner fixture directory.
    FixtureGen(Box<FixtureGenArgs>),
    /// Regenerate the title documents from the registry and fixtures.
    TitlesGen(TitlesGenArgs),
    /// Regenerate the `docs/cli/` pages from this command tree.
    CliGen(CliGenArgs),
    /// Regenerate Cargo-derived regions of `docs/architecture/workspace.md`.
    WorkspaceGen(WorkspaceGenArgs),
    /// Regenerate the SPU sequence-relation catalog from its rows.
    RelationsGen(RelationsGenArgs),
    /// Check a fused form's result states against the relation catalog.
    RelationsCheck(RelationsCheckArgs),
    /// Print a shell completion script for this command tree.
    Completions(CompletionsArgs),
    /// Emit a title-manifest stub from an install record.
    GenManifest(GenManifestArgs),
    /// Re-measure titles and rewrite their committed anchors.
    RecordAnchors(RecordAnchorsArgs),
    /// Build the local oracle-gap overlay from the operator checkout.
    OracleGap,
    /// Replay an RPCS3 PPU instruction trace and report each decoded kind.
    PpuTraceReplay(PpuTraceReplayArgs),
    /// Run a typed interpreter or decoder campaign.
    Fuzz(FuzzArgs),
}

impl ReadsGlobals for DevCommand {
    fn globals_read(&self) -> GlobalsRead {
        match self {
            Self::Ref(args) => args.globals_read(),
            Self::Disasm(args) => args.globals_read(),
            Self::SpuDisasm(args) => args.globals_read(),
            Self::SpuCensus(args) => args.globals_read(),
            Self::PpuCensus(args) => args.globals_read(),
            Self::PpuCoverageGen(args) => args.globals_read(),
            Self::PrxImports(args) => args.globals_read(),
            Self::Funcs(args) => args.globals_read(),
            Self::Lv2Discover(args) => args.globals_read(),
            Self::Lv2Census(args) => args.globals_read(),
            Self::HypercallCensus(args) => args.globals_read(),
            Self::RepositoryCensus(args) => args.globals_read(),
            #[cfg(feature = "decrypt")]
            Self::Lv2Extract(args) => args.globals_read(),
            #[cfg(feature = "decrypt")]
            Self::CallerCensus(args) => args.globals_read(),
            Self::Rpcs3Attribute(args) => args.globals_read(),
            Self::FixtureGen(args) => args.globals_read(),
            Self::TitlesGen(args) => args.globals_read(),
            Self::CliGen(args) => args.globals_read(),
            Self::WorkspaceGen(args) => args.globals_read(),
            Self::RelationsGen(args) => args.globals_read(),
            Self::RelationsCheck(args) => args.globals_read(),
            Self::Completions(args) => args.globals_read(),
            Self::GenManifest(args) => args.globals_read(),
            Self::RecordAnchors(args) => args.globals_read(),
            Self::OracleGap => GlobalsRead {
                vfs_root: true,
                format: false,
                quiet: false,
                verbose: false,
                force_ansi: false,
            },
            Self::PpuTraceReplay(args) => args.globals_read(),
            Self::Fuzz(args) => args.globals_read(),
        }
    }
}

#[derive(Debug, clap::Args)]
pub(crate) struct Lv2CensusArgs {
    /// Decrypted kernel ELF, or a SELF the configured vault can open.
    #[arg(value_name = "ELF")]
    pub path: PathBuf,
    /// Select the firmware version from `pup.tsv`.
    #[arg(long, value_name = "VERSION")]
    pub fw: String,
    /// Use the source PUP's SHA-256 from `pup.tsv`.
    #[arg(long, value_name = "SHA256")]
    pub pup_sha256: String,
    /// Write the archive rows to this directory.
    #[arg(long, value_name = "DIR", default_value = "docs/reference/lv2")]
    pub output_dir: PathBuf,
    /// Replace all rows for this firmware with rows from the selected PUP.
    #[arg(long)]
    pub replace_version: bool,
}

impl ReadsGlobals for Lv2CensusArgs {
    fn globals_read(&self) -> GlobalsRead {
        GlobalsRead {
            vfs_root: true,
            format: false,
            quiet: false,
            verbose: false,
            force_ansi: false,
        }
    }
}

/// `cellgov dev hypercall-census`
#[derive(Debug, clap::Args)]
pub(crate) struct HypercallCensusArgs {
    /// Decrypted kernel ELF, or a SELF the configured vault can open.
    #[arg(value_name = "ELF")]
    pub path: PathBuf,
    /// Select the firmware version from `pup.tsv`.
    #[arg(long, value_name = "VERSION")]
    pub fw: String,
    /// Use the source PUP's SHA-256 from `pup.tsv`.
    #[arg(long, value_name = "SHA256")]
    pub pup_sha256: String,
    /// Write the two hypercall site tables to this directory.
    #[arg(long, value_name = "DIR", default_value = "docs/reference/lv1")]
    pub output_dir: PathBuf,
}

impl ReadsGlobals for HypercallCensusArgs {
    fn globals_read(&self) -> GlobalsRead {
        GlobalsRead {
            vfs_root: true,
            format: false,
            quiet: false,
            verbose: false,
            force_ansi: false,
        }
    }
}

/// `cellgov dev repository-census`
#[derive(Debug, clap::Args)]
pub(crate) struct RepositoryCensusArgs {
    /// Decrypted kernel ELF, or a SELF the configured vault can open.
    #[arg(value_name = "ELF")]
    pub path: PathBuf,
    /// Select the firmware version from `pup.tsv`.
    #[arg(long, value_name = "VERSION")]
    pub fw: String,
    /// Use the source PUP's SHA-256 from `pup.tsv`.
    #[arg(long, value_name = "SHA256")]
    pub pup_sha256: String,
    /// Serve the files of this installed `dev_flash` tree to the kernel. Without it, the boot stops at the first read of `/dev_flash`.
    // The command that rewrites the committed table boots without the tree, so
    // the rows of a boot with it never go to the default directory.
    #[arg(long, value_name = "DIR", requires = "output_dir")]
    pub dev_flash: Option<PathBuf>,
    /// Serve an empty volume to the kernel for `/dev_flash2`. The layout is CellGov's own. Without it, the boot stops at the first read of `/dev_flash2`.
    #[arg(long, requires = "dev_flash")]
    pub empty_dev_flash2: bool,
    /// Serve the files of the `dev_flash3` tree beside the `--dev-flash` tree to the kernel. Without it, the boot stops at the first read of `/dev_flash3`.
    #[arg(long, requires = "dev_flash")]
    pub dev_flash3: bool,
    /// Serve the files of this tree to the kernel as the volume of `/dev_hdd0`, and an empty volume for `/dev_hdd1`. Both layouts are CellGov's own. Without it, the boot stops at the first read of the disk's volumes.
    #[arg(long, value_name = "DIR", requires = "dev_flash")]
    pub dev_hdd0: Option<PathBuf>,
    /// List each storage read and write that the kernel asked for: the device, the region, the first sector and the number of sectors.
    #[arg(long)]
    pub list_storage_requests: bool,
    /// Write the repository read table to this directory.
    #[arg(long, value_name = "DIR", default_value = "docs/reference/lv1")]
    pub output_dir: PathBuf,
    /// Stop the boot after this many runtime steps.
    #[arg(long, value_name = "N", default_value_t = 10_000_000)]
    pub max_steps: usize,
    #[command(flatten)]
    pub guest_output: GuestOutputArgs,
    #[command(flatten)]
    pub log: BootLogArgs,
}

impl ReadsGlobals for RepositoryCensusArgs {
    fn globals_read(&self) -> GlobalsRead {
        GlobalsRead {
            vfs_root: true,
            format: false,
            quiet: true,
            verbose: false,
            force_ansi: false,
        }
    }
}

#[cfg(feature = "decrypt")]
#[derive(Debug, clap::Args)]
#[command(group = clap::ArgGroup::new("caller-census-scope")
    .required(true)
    .args(["all", "fw"]))]
pub(crate) struct CallerCensusArgs {
    /// Scan every installed firmware, with title firmware first.
    #[arg(long)]
    pub all: bool,
    /// Scan one installed firmware version.
    #[arg(long, value_name = "VERSION")]
    pub fw: Option<String>,
    /// Write the three archive tables to this directory.
    #[arg(long, value_name = "DIR", default_value = "docs/reference/lv2")]
    pub output_dir: PathBuf,
}

#[cfg(feature = "decrypt")]
impl ReadsGlobals for CallerCensusArgs {
    fn globals_read(&self) -> GlobalsRead {
        GlobalsRead {
            vfs_root: true,
            format: false,
            quiet: false,
            verbose: false,
            force_ansi: false,
        }
    }
}

/// `cellgov dev lv2-extract`
#[cfg(feature = "decrypt")]
#[derive(Debug, clap::Args)]
#[command(after_help = "Firmware selection:
  --fw names an installed version. Without it, the only installed
  version is selected; none or several installed versions are refused.")]
pub(crate) struct Lv2ExtractArgs {
    /// Installed firmware version. Omit when the store holds exactly one.
    #[arg(long, value_name = "VERSION")]
    pub fw: Option<String>,
    /// Directory that receives the plaintext kernel ELF.
    #[arg(long, value_name = "DIR", required = true)]
    pub output_dir: PathBuf,
}

#[cfg(feature = "decrypt")]
impl ReadsGlobals for Lv2ExtractArgs {
    fn globals_read(&self) -> GlobalsRead {
        GlobalsRead {
            vfs_root: true,
            format: true,
            quiet: false,
            verbose: false,
            force_ansi: false,
        }
    }
}

/// `cellgov dev disasm`
#[derive(Debug, clap::Args)]
#[command(after_help = format!("{SCE_INPUT_USAGE_NOTE}

{DISASM_EXIT_CODES}"))]
pub(crate) struct DisasmArgs {
    /// Guest ELF, PRX, or SELF.
    #[arg(value_name = "ELF")]
    pub elf_path: String,
    /// Virtual address to start at; must be 4-byte aligned.
    #[arg(long, value_name = "HEX", value_parser = value::hex_u64)]
    pub vaddr: u64,
    /// Instruction count.
    #[arg(long, value_name = "N", default_value_t = 16, value_parser = disasm_count)]
    pub count: usize,
    /// Build the OPD function map and annotate branch targets.
    #[arg(long)]
    pub symbolize: bool,
}

impl ReadsGlobals for DisasmArgs {
    fn globals_read(&self) -> GlobalsRead {
        GlobalsRead {
            vfs_root: true,
            format: false,
            quiet: false,
            verbose: false,
            force_ansi: false,
        }
    }
}

/// The outcomes `dev spu-disasm` has beyond the shared 0-5 contract.
const SPU_DISASM_EXIT_CODES: &str = "Exit codes particular to this command:
  20   at least one word is no instruction the CBE runs
  141  stdout was closed by a downstream reader";

/// How `dev spu-disasm` picks its image.
const SPU_DISASM_INPUT_NOTE: &str = "Input:
  An SPU ELF is disassembled from its entry point, or from --lsa. A file
  that holds SPU ELFs inside it (a PPU executable or PRX) lists them;
  --image N picks one. A local-store capture that boot run
  --save-spu-local-store wrote is disassembled from the unit's PC, or from
  --lsa. --raw reads the file, past --skip bytes, as a local-store image
  placed at --base.";

/// `cellgov dev spu-disasm`
#[derive(Debug, clap::Args)]
#[command(after_help = format!("{SPU_DISASM_INPUT_NOTE}

{SCE_INPUT_USAGE_NOTE}

{SPU_DISASM_EXIT_CODES}"))]
pub(crate) struct SpuDisasmArgs {
    /// SPU ELF, a file holding SPU ELFs, a SELF, or a raw image.
    #[arg(value_name = "PATH")]
    pub path: String,
    /// Disassemble the Nth SPU ELF found in the file, from 0.
    #[arg(long, value_name = "N", conflicts_with = "raw")]
    pub image: Option<usize>,
    /// Read the file as a raw local-store image.
    #[arg(long)]
    pub raw: bool,
    /// Local-store address a raw image loads at.
    #[arg(long, value_name = "HEX", value_parser = value::hex_u32, default_value = "0", requires = "raw")]
    pub base: u32,
    /// Bytes at the start of a raw file that are not the image.
    #[arg(long, value_name = "HEX", value_parser = value::hex_u32, default_value = "0", requires = "raw")]
    pub skip: u32,
    /// Local-store address to start at; defaults to the ELF entry, or
    /// --base for a raw image.
    #[arg(long, value_name = "HEX", value_parser = value::hex_u32)]
    pub lsa: Option<u32>,
    /// Instruction count.
    #[arg(long, value_name = "N", default_value_t = 16, value_parser = disasm_count)]
    pub count: usize,
}

impl ReadsGlobals for SpuDisasmArgs {
    fn globals_read(&self) -> GlobalsRead {
        GlobalsRead {
            vfs_root: true,
            format: false,
            quiet: false,
            verbose: false,
            force_ansi: false,
        }
    }
}

/// Which titles `cellgov dev spu-census` and `cellgov dev ppu-census`
/// read.
#[derive(Debug, clap::Args)]
#[group(required = true, multiple = false)]
pub(crate) struct TitleCensusScope {
    /// Every title in the registry.
    #[arg(long)]
    pub all: bool,
    /// One title, by short name.
    #[arg(long, value_name = "NAME")]
    pub title: Option<String>,
}

/// What `dev spu-census` reads and counts.
const SPU_CENSUS_NOTE: &str = "Scope:
  Every installed version of each title: the base tree and each update
  tree. Each ELF, SELF or SPRX file in them is read; a SELF this build
  cannot decrypt is listed as skipped. Each SPU ELF found in them is
  counted once, however many files hold it: the words of its executable
  PT_LOAD segments. A title that ships inside the firmware is skipped.";

/// `cellgov dev spu-census`
#[derive(Debug, clap::Args)]
#[command(after_help = format!("{SPU_CENSUS_NOTE}

{SCE_INPUT_USAGE_NOTE}"))]
pub(crate) struct SpuCensusArgs {
    #[command(flatten)]
    pub scope: TitleCensusScope,
}

impl ReadsGlobals for SpuCensusArgs {
    fn globals_read(&self) -> GlobalsRead {
        GlobalsRead {
            vfs_root: true,
            format: true,
            quiet: false,
            verbose: false,
            force_ansi: false,
        }
    }
}

/// What `dev ppu-census` reads and counts.
const PPU_CENSUS_NOTE: &str = "Scope:
  Every installed version of each title: the base tree and each update
  tree. Each ELF, SELF or SPRX file in them is read; a SELF this build
  cannot decrypt is listed as unread. Each PPU ELF found is counted once,
  however many files hold it: the words of its executable sections, or of
  its executable PT_LOAD segments when it has no section table. A title
  that ships inside the firmware is skipped.

Counts:
  Each word is counted under its architectural unit, as the PPU reference
  set names units: implemented (it decodes and CellGov runs it), refused
  (it decodes and every execution faults, by fault class), or not
  recognized (the decoder rejects it). --format json prints the census
  record that dev ppu-coverage-gen reads from docs/reference/ppu/census.json.";

/// `cellgov dev ppu-census`
#[derive(Debug, clap::Args)]
#[command(after_help = format!("{PPU_CENSUS_NOTE}

{SCE_INPUT_USAGE_NOTE}"))]
pub(crate) struct PpuCensusArgs {
    #[command(flatten)]
    pub scope: TitleCensusScope,
}

impl ReadsGlobals for PpuCensusArgs {
    fn globals_read(&self) -> GlobalsRead {
        GlobalsRead {
            vfs_root: true,
            format: true,
            quiet: false,
            verbose: false,
            force_ansi: false,
        }
    }
}

/// `cellgov dev ppu-coverage-gen`
#[derive(Debug, clap::Args)]
pub(crate) struct PpuCoverageGenArgs {
    /// The census record to read.
    #[arg(
        long,
        value_name = "PATH",
        default_value = "docs/reference/ppu/census.json"
    )]
    pub census: PathBuf,
    /// The coverage table to write.
    #[arg(
        long,
        value_name = "PATH",
        default_value = "docs/reference/ppu/coverage.md"
    )]
    pub output: PathBuf,
}

impl ReadsGlobals for PpuCoverageGenArgs {
    fn globals_read(&self) -> GlobalsRead {
        GlobalsRead {
            vfs_root: false,
            format: false,
            quiet: false,
            verbose: false,
            force_ansi: false,
        }
    }
}

fn disasm_count(s: &str) -> Result<usize, CliArgError> {
    value::bounded_count(s, "count", MAX_DISASM_COUNT)
}

/// `cellgov dev prx-imports`
#[derive(Debug, clap::Args)]
#[command(after_help = SCE_INPUT_USAGE_NOTE)]
pub(crate) struct PrxImportsArgs {
    /// A `.prx`, `.sprx`, or title executable.
    #[arg(value_name = "PATH")]
    pub path: PathBuf,
    /// Show only the import whose stub sits at this file-relative
    /// address.
    #[arg(long, value_name = "HEX", value_parser = value::hex_u32)]
    pub at: Option<u32>,
    /// Show only imports from this module.
    #[arg(long, value_name = "NAME")]
    pub module: Option<String>,
    /// Write the decrypted plaintext ELF here.
    #[arg(long, value_name = "PATH")]
    pub save_elf: Option<PathBuf>,
}

impl ReadsGlobals for PrxImportsArgs {
    fn globals_read(&self) -> GlobalsRead {
        GlobalsRead {
            vfs_root: true,
            format: false,
            quiet: false,
            verbose: false,
            force_ansi: false,
        }
    }
}

impl PrxImportsArgs {
    /// The caller reports a file-wide tally only for an unfiltered run.
    pub fn is_unfiltered(&self) -> bool {
        self.at.is_none() && self.module.is_none()
    }
}

/// `cellgov dev funcs`
#[derive(Debug, clap::Args)]
#[command(after_help = SCE_INPUT_USAGE_NOTE)]
pub(crate) struct FuncsArgs {
    /// Guest ELF, PRX, or SELF.
    #[arg(value_name = "ELF")]
    pub path: String,
    /// Emit the map as JSON instead of a table.
    #[arg(long)]
    pub json: bool,
}

impl ReadsGlobals for FuncsArgs {
    fn globals_read(&self) -> GlobalsRead {
        GlobalsRead {
            vfs_root: true,
            format: false,
            quiet: false,
            verbose: false,
            force_ansi: false,
        }
    }
}

#[derive(Debug, clap::Args)]
#[command(after_help = SCE_INPUT_USAGE_NOTE)]
pub(crate) struct Lv2DiscoverArgs {
    /// Decrypted LV2 kernel ELF, or an SCE wrapper in a decrypt build.
    #[arg(value_name = "ELF")]
    pub path: String,
}

impl ReadsGlobals for Lv2DiscoverArgs {
    fn globals_read(&self) -> GlobalsRead {
        GlobalsRead {
            vfs_root: true,
            format: true,
            quiet: false,
            verbose: false,
            force_ansi: false,
        }
    }
}

/// The outcomes `dev ppu-trace-replay` has beyond the shared 0-5 contract.
const PPU_TRACE_REPLAY_EXIT_CODES: &str = "Failure classes:
  undefined          the documents leave every differing bit undefined
  cellgov-defect     a console vector with the record's inputs agrees with RPCS3
  rpcs3-divergence   a console vector with the record's inputs agrees with CellGov
  context-dependent  the outcome depends on state one replayed instruction lacks
  unclassified       no other class fits

Exit codes particular to this command:
  1   a failure is a cellgov-defect or unclassified; also the shared
      failed-operation status when TRACE or --references could not be
      read or parsed
  10  no failure needs triage and no record was replayed: the trace
      holds none, or --skip-context-dependent skipped every one
  141 stdout was closed by a downstream reader";

/// `cellgov dev ppu-trace-replay`
#[derive(Debug, clap::Args)]
#[command(after_help = PPU_TRACE_REPLAY_EXIT_CODES)]
pub(crate) struct PpuTraceReplayArgs {
    /// The trace the patched RPCS3 wrote.
    #[arg(value_name = "TRACE")]
    pub trace: PathBuf,
    /// Directory of PPU reference files whose console vectors decide a
    /// failure.
    #[arg(long, value_name = "DIR")]
    pub references: Option<PathBuf>,
    /// Count the reservation and time-base records as skipped.
    #[arg(long)]
    pub skip_context_dependent: bool,
    /// Most failures to list; the counts cover every record.
    #[arg(long, value_name = "N", default_value_t = 20)]
    pub max_failures: usize,
}

impl ReadsGlobals for PpuTraceReplayArgs {
    fn globals_read(&self) -> GlobalsRead {
        GlobalsRead {
            vfs_root: false,
            format: true,
            quiet: false,
            verbose: false,
            force_ansi: false,
        }
    }
}

/// `cellgov dev rpcs3-attribute`
#[derive(Debug, clap::Args)]
#[command(group = clap::ArgGroup::new("attribute-query").required(true).multiple(true))]
pub(crate) struct Rpcs3AttributeArgs {
    /// The HLE trace to read.
    #[arg(long, value_name = "PATH")]
    pub trace: PathBuf,
    /// Report the calls that wrote this guest address.
    #[arg(long, value_name = "HEX", group = "attribute-query", value_parser = value::hex_u64)]
    pub addr: Option<u64>,
    /// Bytes covered from `--addr`, hex like the address (default 1).
    #[arg(long, value_name = "HEX", requires = "addr", value_parser = value::hex_u64)]
    pub len: Option<u64>,
    /// List every call in the trace.
    #[arg(long, group = "attribute-query")]
    pub list: bool,
    /// Rank the calls by how much they wrote.
    #[arg(long, group = "attribute-query")]
    pub ranked: bool,
    /// Report only calls whose name contains this substring.
    #[arg(long, value_name = "SUBSTR", group = "attribute-query")]
    pub name: Option<String>,
}

impl ReadsGlobals for Rpcs3AttributeArgs {
    fn globals_read(&self) -> GlobalsRead {
        GlobalsRead {
            vfs_root: false,
            format: false,
            quiet: false,
            verbose: false,
            force_ansi: false,
        }
    }
}

/// `cellgov dev fixture-gen`
#[derive(Debug, clap::Args)]
pub(crate) struct FixtureGenArgs {
    /// The title manifest the fixture is generated for.
    #[arg(long, value_name = "PATH")]
    pub manifest: PathBuf,
    /// CellGov's observation JSON.
    #[arg(long, value_name = "PATH")]
    pub cellgov: String,
    /// The other runner's observation JSON.
    #[arg(long, value_name = "PATH")]
    pub rpcs3: String,
    /// Fixture tree the cell's directory is created under.
    #[arg(long, value_name = "DIR")]
    pub fixtures_dir: Option<PathBuf>,
    /// Write the fixture even when the two observations disagree.
    #[arg(long)]
    pub allow_divergence: bool,
    #[command(flatten)]
    pub selection: BootSelection,
}

impl ReadsGlobals for FixtureGenArgs {
    fn globals_read(&self) -> GlobalsRead {
        GlobalsRead {
            vfs_root: true,
            format: false,
            quiet: false,
            verbose: false,
            force_ansi: false,
        }
    }
}

/// `cellgov dev titles-gen`
#[derive(Debug, clap::Args)]
pub(crate) struct TitlesGenArgs {
    /// Title registry directory.
    #[arg(long, value_name = "DIR")]
    pub registry: Option<String>,
    /// Cross-runner fixture directory.
    #[arg(long, value_name = "DIR")]
    pub fixtures_dir: Option<String>,
    /// Directory the generated documents are written under.
    #[arg(long, value_name = "DIR")]
    pub output_dir: Option<String>,
}

impl ReadsGlobals for TitlesGenArgs {
    fn globals_read(&self) -> GlobalsRead {
        GlobalsRead {
            vfs_root: false,
            format: false,
            quiet: false,
            verbose: false,
            force_ansi: false,
        }
    }
}

/// `cellgov dev cli-gen`
#[derive(Debug, clap::Args)]
pub(crate) struct CliGenArgs {
    /// Directory to write the reference pages into.
    #[arg(long, value_name = "DIR")]
    pub output: Option<PathBuf>,
}

impl ReadsGlobals for CliGenArgs {
    fn globals_read(&self) -> GlobalsRead {
        GlobalsRead {
            vfs_root: false,
            format: false,
            quiet: false,
            verbose: false,
            force_ansi: false,
        }
    }
}

/// `cellgov dev workspace-gen`
#[derive(Debug, clap::Args)]
pub(crate) struct WorkspaceGenArgs {
    /// Architecture document to update.
    #[arg(long, value_name = "PATH")]
    pub output: Option<PathBuf>,
}

impl ReadsGlobals for WorkspaceGenArgs {
    fn globals_read(&self) -> GlobalsRead {
        GlobalsRead {
            vfs_root: false,
            format: false,
            quiet: false,
            verbose: false,
            force_ansi: false,
        }
    }
}

/// `cellgov dev relations-gen`
#[derive(Debug, clap::Args)]
pub(crate) struct RelationsGenArgs {
    /// Directory that receives the catalog's Markdown and JSON files.
    #[arg(long, value_name = "DIR")]
    pub output_dir: Option<PathBuf>,
}

impl ReadsGlobals for RelationsGenArgs {
    fn globals_read(&self) -> GlobalsRead {
        GlobalsRead {
            vfs_root: false,
            format: false,
            quiet: false,
            verbose: false,
            force_ansi: false,
        }
    }
}

/// What `dev relations-check` reads and reports.
const RELATIONS_CHECK_NOTE: &str = "Input:
  FILE holds result states. Each entry names a catalog row, a register
  assignment, a start state, and the state a fused form leaves from it;
  docs/reference/spu/sequence_relations.md gives the form. The command
  runs the row's sequence A from each start state and compares the
  complete observed state. It runs nothing from the file. A result state
  that differs gives status 4.";

/// `cellgov dev relations-check`
#[derive(Debug, clap::Args)]
#[command(after_help = RELATIONS_CHECK_NOTE)]
pub(crate) struct RelationsCheckArgs {
    /// The result-state file.
    #[arg(value_name = "FILE")]
    pub path: PathBuf,
}

impl ReadsGlobals for RelationsCheckArgs {
    fn globals_read(&self) -> GlobalsRead {
        GlobalsRead {
            vfs_root: false,
            format: false,
            quiet: false,
            verbose: false,
            force_ansi: false,
        }
    }
}

/// Where each shell reads a completion script from, and the outcome
/// `dev completions` has beyond the shared 0-5 contract.
const COMPLETIONS_INSTALL_NOTE: &str = "\
The script goes to stdout; redirect it to where the shell reads it:

  bash  cellgov dev completions bash > ~/.local/share/bash-completion/completions/cellgov
  zsh   cellgov dev completions zsh > \"${fpath[1]}/_cellgov\"
  pwsh  cellgov dev completions pwsh >> $PROFILE

Exit codes particular to this command:
  141  stdout was closed by a downstream reader";

/// `cellgov dev completions`
#[derive(Debug, clap::Args)]
#[command(after_help = COMPLETIONS_INSTALL_NOTE)]
pub(crate) struct CompletionsArgs {
    /// Shell the script is written for.
    #[arg(value_name = "SHELL", value_enum)]
    pub shell: CompletionShell,
}

impl ReadsGlobals for CompletionsArgs {
    fn globals_read(&self) -> GlobalsRead {
        GlobalsRead {
            vfs_root: false,
            format: false,
            quiet: false,
            verbose: false,
            force_ansi: false,
        }
    }
}

/// The shells `dev completions` writes a script for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum CompletionShell {
    Bash,
    Zsh,
    Pwsh,
}

/// Which record `gen-manifest` generates from.
const GEN_MANIFEST_SCOPE: &str = "Notes:
  A title's base record generates that title's manifest; a title-update
  record is refused by name. The stub's system_ver is read from the
  installed tree's PARAM.SFO. That tree, and the record directory
  --title-id and --firmware default to, sit under the store root
  --vfs-root names, so the tree must be present there. A firmware
  record generates the manifest for the system software the firmware
  ships. That manifest names no firmware version: the store holds the
  version, and the manifest resolves against whichever firmware --fw
  selects.";

/// `cellgov dev gen-manifest`
#[derive(Debug, clap::Args)]
#[command(after_help = GEN_MANIFEST_SCOPE)]
#[command(group = clap::ArgGroup::new("gen-manifest-record")
    .required(true)
    .args(["record", "title_id", "firmware"]))]
pub(crate) struct GenManifestArgs {
    /// An install record to read directly.
    #[arg(long, value_name = "PATH", conflicts_with = "installs")]
    pub record: Option<PathBuf>,
    /// A title id whose base record is looked up under `--installs`.
    #[arg(long, value_name = "ID")]
    pub title_id: Option<String>,
    /// A firmware version whose record is looked up under `--installs`.
    #[arg(long, value_name = "VERSION")]
    pub firmware: Option<String>,
    /// Install-records directory `--title-id` and `--firmware` are
    /// resolved under.
    #[arg(long, value_name = "DIR")]
    pub installs: Option<PathBuf>,
    /// Registry directory the stub is written into.
    #[arg(long, value_name = "DIR")]
    pub registry: Option<PathBuf>,
    /// Overwrite an existing manifest.
    #[arg(long)]
    pub force: bool,
}

impl ReadsGlobals for GenManifestArgs {
    fn globals_read(&self) -> GlobalsRead {
        GlobalsRead {
            vfs_root: true,
            format: false,
            quiet: false,
            verbose: false,
            force_ansi: false,
        }
    }
}

/// Which titles `cellgov dev record-anchors` re-measures.
#[derive(Debug, clap::Args)]
#[group(required = true, multiple = false)]
pub(crate) struct AnchorScope {
    /// Re-measure every title in the registry.
    #[arg(long)]
    pub all: bool,
    /// Re-measure one title by short name.
    #[arg(long, value_name = "NAME")]
    pub title: Option<String>,
}

/// `cellgov dev record-anchors`
#[derive(Debug, clap::Args)]
pub(crate) struct RecordAnchorsArgs {
    #[command(flatten)]
    pub scope: AnchorScope,
    /// Record only the declared cells at this firmware version.
    #[arg(long, value_name = "VERSION")]
    pub fw: Option<String>,
    /// Record only the declared cells at this game version.
    #[arg(long, value_name = "base|VERSION")]
    pub game_ver: Option<String>,
    /// Registry directory; must be the one the measurement reads.
    #[arg(long, value_name = "DIR")]
    pub registry: Option<PathBuf>,
}

impl ReadsGlobals for RecordAnchorsArgs {
    fn globals_read(&self) -> GlobalsRead {
        GlobalsRead {
            vfs_root: false,
            format: false,
            quiet: true,
            verbose: false,
            force_ansi: true,
        }
    }
}
