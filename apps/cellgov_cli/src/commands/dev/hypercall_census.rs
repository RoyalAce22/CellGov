//! Replaces one PUP's LV1 hypercall site rows using its kernel ELF from `kernel.tsv`.
//! The report also lists escape walks that reach a step or call-depth limit.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use cellgov_lv1_archive::{
    self as lv1_archive, HypercallCensus, HypercallSiteRow, HypercallUnresolvedRow, HYPERCALL_SITE,
    HYPERCALL_UNRESOLVED,
};
use cellgov_lv2_archive::{self as archive, ExtractionError};
use cellgov_ppu::caller_census::{
    scan_hypercalls_with_cut_offs, CallerScanError, CallerSite, HypercallScan,
};
use cellgov_ps3_abi::hw::ppu_mmu::REAL_MODE_IGNORED_EA;

use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::parse::{Globals, GlobalsRead, ReadsGlobals};
use crate::cli::reference::Examples;
use crate::cli::self_load::{decrypt_ppu_self, load_file};
use crate::lv2_tables::{check_committed_kernel, CommittedKernelError};

pub(super) const EXAMPLES: Examples = Examples {
    path: "dev hypercall-census",
    lines: &[
        "cellgov dev hypercall-census ../cellgov-output/lv2_kernel-3.55.elf --fw 3.55 --pup-sha256 334e60a4ef5843a688c1c6aebf0951c3259429233c7a5aca5a24f0edad78a192",
        "cellgov dev hypercall-census ../cellgov-output/lv2_kernel-3.55.elf --fw 3.55 --pup-sha256 334e60a4ef5843a688c1c6aebf0951c3259429233c7a5aca5a24f0edad78a192 --output-dir ../hypercall-census",
    ],
};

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

#[derive(Debug, thiserror::Error)]
enum HypercallCensusError {
    #[error(transparent)]
    PupTable(#[from] crate::lv2_tables::CommittedPupError),
    #[error(transparent)]
    Extraction(#[from] ExtractionError),
    #[error(transparent)]
    Kernel(#[from] CommittedKernelError),
    #[error("scan kernel: {0}")]
    Scan(#[from] CallerScanError),
    #[error(
        "existing hypercall census is partial under {}; hypercall_site.tsv and \
         hypercall_unresolved.tsv must both be present or both absent",
        path.display()
    )]
    ExistingPartial { path: PathBuf },
    #[error("read existing {}: {source}", path.display())]
    Read {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("parse existing {table}: {source}")]
    Parse {
        table: &'static str,
        #[source]
        source: cellgov_archive::ArchiveError,
    },
    #[error("render {table}: {source}")]
    Render {
        table: &'static str,
        #[source]
        source: cellgov_archive::ArchiveError,
    },
    #[error("create output directory {}: {source}", path.display())]
    CreateOutput {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("write {}: {source}", path.display())]
    Write {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
}

pub(super) fn run(
    args: &HypercallCensusArgs,
    globals: &Globals,
) -> Result<CommandExitCode, CommandError> {
    let vfs_root = crate::cli::title::resolve_ps3_vfs_root(globals.vfs_root.as_deref())?;
    let raw = load_file(&args.path.to_string_lossy())?;
    let elf = decrypt_ppu_self(&raw, &args.path.to_string_lossy(), &vfs_root)?;
    let summary = emit(args, &elf)
        .map_err(|error| CommandError::failed(format!("hypercall-census: {error}")))?;
    println!(
        "hypercall-census: firmware {} PUP {} -> {} numbers, {} resolved sites, {} unresolved sites under {}",
        args.fw,
        args.pup_sha256,
        summary.numbers,
        summary.resolved,
        summary.unresolved,
        args.output_dir.display()
    );
    println!("{}", cut_off_report(&args.fw, &summary.cut_off_walks));
    Ok(CommandExitCode::SUCCESS)
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct EmitSummary {
    numbers: usize,
    resolved: usize,
    unresolved: usize,
    /// Guest address of each word whose built constant the scan takes to
    /// escape because its escape walk stopped at a limit, in ascending
    /// order.
    cut_off_walks: Vec<u64>,
}

fn cut_off_report(fw: &str, cut_off_walks: &[u64]) -> String {
    let addresses: Vec<String> = cut_off_walks
        .iter()
        .map(|address| format!("0x{address:x}"))
        .collect();
    let list = if addresses.is_empty() {
        "none".to_string()
    } else {
        addresses.join(", ")
    };
    format!(
        "hypercall-census: firmware {fw}: {} escape walks stopped at a limit: {list}",
        cut_off_walks.len()
    )
}

fn emit(args: &HypercallCensusArgs, elf: &[u8]) -> Result<EmitSummary, HypercallCensusError> {
    let pups = crate::lv2_tables::committed_pup_rows()?;
    archive::select_pup(&pups, &args.pup_sha256, &args.fw)?;
    check_committed_kernel(&args.pup_sha256, elf)?;
    write_census(args, elf)
}

fn write_census(
    args: &HypercallCensusArgs,
    elf: &[u8],
) -> Result<EmitSummary, HypercallCensusError> {
    let HypercallScan {
        sites,
        cut_off_walks,
    } = scan_hypercalls_with_cut_offs(elf)?;
    let scan = census_of(&args.pup_sha256, &sites);
    let summary = EmitSummary {
        numbers: scan.sites.len(),
        resolved: scan.sites.iter().map(|row| row.sites.len()).sum(),
        unresolved: scan.unresolved.iter().map(|row| row.sites.len()).sum(),
        cut_off_walks,
    };
    let mut census = load_existing(&args.output_dir)?;
    census.replace_pup(&args.pup_sha256, scan);
    let site_text = render(
        &HYPERCALL_SITE,
        lv1_archive::hypercall_site_tsv(&census.sites),
    )?;
    let unresolved_text = render(
        &HYPERCALL_UNRESOLVED,
        lv1_archive::hypercall_unresolved_tsv(&census.unresolved),
    )?;
    write(&args.output_dir.join(HYPERCALL_SITE.file()), &site_text)?;
    write(
        &args.output_dir.join(HYPERCALL_UNRESOLVED.file()),
        &unresolved_text,
    )?;
    Ok(summary)
}

/// The rows of one kernel's sites: each number's real addresses, and the
/// unresolved ones.
fn census_of(pup_sha256: &str, sites: &[CallerSite]) -> HypercallCensus {
    let mut by_number: BTreeMap<u16, Vec<u64>> = BTreeMap::new();
    let mut unresolved = Vec::new();
    for site in sites {
        let real = site.address & !REAL_MODE_IGNORED_EA;
        match site.ordinal {
            Some(number) => by_number.entry(number).or_default().push(real),
            None => unresolved.push(real),
        }
    }
    HypercallCensus {
        sites: by_number
            .into_iter()
            .map(|(number, mut sites)| {
                sites.sort_unstable();
                HypercallSiteRow {
                    pup_sha256: pup_sha256.to_string(),
                    number: u64::from(number),
                    sites,
                }
            })
            .collect(),
        unresolved: vec![HypercallUnresolvedRow {
            pup_sha256: pup_sha256.to_string(),
            sites: {
                unresolved.sort_unstable();
                unresolved
            },
        }],
    }
}

/// One table's rendered text, or the render error naming the table.
fn render(
    table: &cellgov_archive::TableSpec,
    rendered: Result<String, cellgov_archive::ArchiveError>,
) -> Result<String, HypercallCensusError> {
    rendered.map_err(|source| HypercallCensusError::Render {
        table: table.name,
        source,
    })
}

fn load_existing(output_dir: &Path) -> Result<HypercallCensus, HypercallCensusError> {
    let site_path = output_dir.join(HYPERCALL_SITE.file());
    let unresolved_path = output_dir.join(HYPERCALL_UNRESOLVED.file());
    match (site_path.is_file(), unresolved_path.is_file()) {
        (false, false) => Ok(HypercallCensus::default()),
        (true, true) => Ok(HypercallCensus {
            sites: read_rows(
                &site_path,
                &HYPERCALL_SITE,
                lv1_archive::hypercall_site_rows,
            )?,
            unresolved: read_rows(
                &unresolved_path,
                &HYPERCALL_UNRESOLVED,
                lv1_archive::hypercall_unresolved_rows,
            )?,
        }),
        _ => Err(HypercallCensusError::ExistingPartial {
            path: output_dir.to_path_buf(),
        }),
    }
}

fn read_rows<T>(
    path: &Path,
    spec: &'static cellgov_archive::TableSpec,
    rows: fn(&cellgov_archive::Table) -> Result<Vec<T>, cellgov_archive::ArchiveError>,
) -> Result<Vec<T>, HypercallCensusError> {
    let text = std::fs::read_to_string(path).map_err(|source| HypercallCensusError::Read {
        path: path.to_path_buf(),
        source,
    })?;
    cellgov_archive::parse(spec, &text)
        .and_then(|table| rows(&table))
        .map_err(|source| HypercallCensusError::Parse {
            table: spec.name,
            source,
        })
}

fn write(path: &Path, text: &str) -> Result<(), HypercallCensusError> {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(parent).map_err(|source| HypercallCensusError::CreateOutput {
        path: parent.to_path_buf(),
        source,
    })?;
    std::fs::write(path, text).map_err(|source| HypercallCensusError::Write {
        path: path.to_path_buf(),
        source,
    })
}

#[cfg(test)]
#[path = "tests/hypercall_census_tests.rs"]
mod tests;
