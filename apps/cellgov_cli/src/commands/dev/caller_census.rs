//! Maps verified firmware modules' syscall callers to rows in the LV2 archive.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use cellgov_archive::{ArchiveError, FIRMWARE};
use cellgov_boot::manifest::TitleRegistry;
use cellgov_install::firmware_verify::{
    self, FirmwareVerifyError, ModuleDivergence, ModuleFault, ModuleImage,
};
use cellgov_install::keys::{KeyVault, KeyVaultError};
use cellgov_lv2_archive::{
    self as archive, CallerCensus, CallerRow, CallerUnresolvedRow, ReachRow, CALLER,
    CALLER_UNRESOLVED, REACH,
};
use cellgov_ppu::caller_census::{
    module_callers, CallerScanError, ModuleCallers, ModuleCallersError,
};
use cellgov_ppu::funcmap::FuncMapError;

use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::parse::{Globals, GlobalsRead, ReadsGlobals};
use crate::cli::reference::Examples;
use crate::composition::refusal::firmware_refusal;
use cellgov_install::store::inventory::{FirmwareEntry, InventoryError, StoreInventory};
use cellgov_install::store::select::{select_firmware, FirmwareSelectError};

pub(super) const EXAMPLES: Examples = Examples {
    path: "dev caller-census",
    lines: &[
        "cellgov dev caller-census --fw 4.93 --output-dir ../caller-census",
        "cellgov dev caller-census --all --output-dir docs/reference/lv2",
    ],
};

/// `cellgov dev caller-census`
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

const FIRMWARE_TSV: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../docs/reference/lv2/tables/firmware.tsv"
));

struct CensusTables {
    census: CallerCensus,
    modules: usize,
    resolved_sites: usize,
    unresolved_sites: usize,
}

#[derive(Debug, thiserror::Error)]
enum CallerCensusError {
    #[error("store inventory: {0}")]
    Inventory(#[from] InventoryError),
    #[error("{}", firmware_refusal(.0))]
    Select(#[from] FirmwareSelectError),
    #[error("title registry: {0}")]
    Registry(#[from] cellgov_boot::manifest::ManifestError),
    #[error("firmware {version}: {source}")]
    Manifest {
        version: String,
        #[source]
        source: FirmwareVerifyError,
    },
    #[error("firmware {version}: record PUP hash {record} disagrees with manifest {manifest}")]
    PupIdentity {
        version: String,
        record: String,
        manifest: String,
    },
    #[error("firmware {version}: {source}")]
    ModuleOpen {
        version: String,
        #[source]
        source: FirmwareVerifyError,
    },
    #[error("firmware {version} module {fault}")]
    ModuleDiverged {
        version: String,
        fault: Box<ModuleFault>,
    },
    #[error("firmware {version} module {module}: plaintext SHA-256 {found} disagrees with manifest {expected}")]
    ModuleModified {
        version: String,
        module: String,
        expected: String,
        found: String,
    },
    #[error("scan firmware {version} module {module}: {source}")]
    ModuleScan {
        version: String,
        module: String,
        #[source]
        source: CallerScanError,
    },
    #[error("map firmware {version} module {module}: {source}")]
    FunctionMap {
        version: String,
        module: String,
        #[source]
        source: FuncMapError,
    },
    #[error("compiled firmware.tsv: {0}")]
    FirmwareTable(#[source] ArchiveError),
    #[error("compiled firmware.tsv: {0}")]
    FirmwareRows(#[source] cellgov_archive::FirmwareTableError),
    #[error(transparent)]
    PupTable(#[from] crate::lv2_tables::CommittedPupError),
    #[error("read existing {}: {source}", path.display())]
    ExistingRead {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("existing caller census is partial under {}; all three tables must be present", path.display())]
    ExistingPartial { path: PathBuf },
    #[error("parse existing {table}.tsv: {source}")]
    ExistingParse {
        table: &'static str,
        #[source]
        source: ArchiveError,
    },
    #[error("render {table}.tsv: {source}")]
    Render {
        table: &'static str,
        #[source]
        source: ArchiveError,
    },
    #[error("create output directory {}: {source}", path.display())]
    CreateOutput {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("output table path {} has no parent", path.display())]
    OutputParent { path: PathBuf },
    #[error("write {}: {source}", path.display())]
    Write {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("key vault: {0}")]
    Vault(#[from] KeyVaultError),
}

pub(super) fn run(
    args: &CallerCensusArgs,
    globals: &Globals,
) -> Result<CommandExitCode, CommandError> {
    let vfs_root = crate::cli::title::resolve_ps3_vfs_root(globals.vfs_root.as_deref())?;
    let mut tables = build(args, &vfs_root)
        .map_err(|error| CommandError::failed(format!("caller-census: {error}")))?;
    merge_existing(&args.output_dir, &mut tables)
        .map_err(|error| CommandError::failed(format!("caller-census: {error}")))?;
    write_tables(&args.output_dir, &tables)
        .map_err(|error| CommandError::failed(format!("caller-census: {error}")))?;
    println!(
        "caller-census: {} module(s), {} resolved site(s), {} unresolved site(s) -> {}",
        tables.modules,
        tables.resolved_sites,
        tables.unresolved_sites,
        args.output_dir.display()
    );
    Ok(CommandExitCode::SUCCESS)
}

fn build(args: &CallerCensusArgs, vfs_root: &Path) -> Result<CensusTables, CallerCensusError> {
    let store = crate::cli::keys::install_root_of(vfs_root);
    let inventory = StoreInventory::read(&store)?;
    let entries = selected_entries(args, &inventory)?;
    let vault = KeyVault::load_for_vfs(&store)?;
    let mut census = CallerCensus::default();
    let mut modules = 0usize;
    let mut resolved_sites = 0usize;
    let mut unresolved_sites = 0usize;

    for entry in entries {
        eprintln!("caller-census: firmware {}", entry.version);
        let manifest =
            firmware_verify::load_manifest(&entry.dev_flash_dir()).map_err(|source| {
                CallerCensusError::Manifest {
                    version: entry.version.clone(),
                    source,
                }
            })?;
        let pup_sha256 = manifest.firmware.pup_sha256.to_hex();
        if pup_sha256 != entry.pup_sha256 {
            return Err(CallerCensusError::PupIdentity {
                version: entry.version,
                record: entry.pup_sha256,
                manifest: pup_sha256,
            });
        }
        let mut files = manifest.files;
        files.sort_by(|a, b| a.path.cmp(&b.path));
        let dev_flash = entry.dev_flash_dir();
        for module in firmware_verify::module_images(&dev_flash, files, &vault) {
            let module = module.map_err(|source| CallerCensusError::ModuleOpen {
                version: entry.version.clone(),
                source,
            })?;
            let (module, elf) = matching_image(&entry.version, module)?;
            let Some(callers) = module_callers(&elf)
                .map_err(|source| analysis_refusal(&entry.version, &module, source))?
            else {
                continue;
            };
            modules += 1;
            resolved_sites += callers.resolved_sites();
            unresolved_sites += callers.unresolved.len();
            push_rows(&mut census, &pup_sha256, &module, callers);
        }
    }
    Ok(CensusTables {
        census,
        modules,
        resolved_sites,
        unresolved_sites,
    })
}

fn selected_entries(
    args: &CallerCensusArgs,
    inventory: &StoreInventory,
) -> Result<Vec<FirmwareEntry>, CallerCensusError> {
    if let Some(fw) = &args.fw {
        let managed = select_firmware(inventory, Some(fw), None)?;
        return Ok(vec![managed.entry]);
    }
    let registry = TitleRegistry::scan_dir(&crate::cli::store::registry_dir())?;
    let title_versions: BTreeSet<&str> = registry
        .iter()
        .flat_map(|manifest| manifest.matrix.iter().map(|cell| cell.key.fw.as_str()))
        .collect();
    let table = cellgov_archive::parse(&FIRMWARE, FIRMWARE_TSV)
        .map_err(CallerCensusError::FirmwareTable)?;
    let firmware_rows = cellgov_archive::firmware_rows(&table);
    cellgov_archive::check_firmware_rows(&firmware_rows)
        .map_err(CallerCensusError::FirmwareRows)?;
    let mut ordered = Vec::new();
    let mut seen = BTreeSet::new();
    for title_first in [true, false] {
        for row in &firmware_rows {
            if title_versions.contains(row.fw.as_str()) != title_first {
                continue;
            }
            if let Some(entry) = inventory.firmware(&row.fw) {
                seen.insert(row.fw.as_str());
                ordered.push(entry.clone());
            }
        }
    }
    for version in inventory.firmware_versions() {
        if !seen.contains(version.as_str()) {
            if let Some(entry) = inventory.firmware(&version) {
                ordered.push(entry.clone());
            }
        }
    }
    Ok(ordered)
}

/// A walked module's entry path and image, or the refusal for a module
/// that does not match its manifest entry.
fn matching_image(
    version: &str,
    module: ModuleImage,
) -> Result<(String, Vec<u8>), CallerCensusError> {
    match module.image {
        Ok(elf) => Ok((module.entry, elf)),
        Err(ModuleDivergence::Modified { expected, found }) => {
            Err(CallerCensusError::ModuleModified {
                version: version.to_string(),
                module: module.entry,
                expected: expected.to_hex(),
                found: found.to_hex(),
            })
        }
        Err(kind) => Err(CallerCensusError::ModuleDiverged {
            version: version.to_string(),
            fault: Box::new(ModuleFault {
                path: module.path,
                kind,
            }),
        }),
    }
}

fn analysis_refusal(version: &str, module: &str, error: ModuleCallersError) -> CallerCensusError {
    let (version, module) = (version.to_string(), module.to_string());
    match error {
        ModuleCallersError::Scan(source) => CallerCensusError::ModuleScan {
            version,
            module,
            source,
        },
        ModuleCallersError::FunctionMap(source) => CallerCensusError::FunctionMap {
            version,
            module,
            source,
        },
    }
}

/// One module's callers as the archive's rows: a caller row per
/// ordinal, one unresolved row, and a reach row per export and ordinal.
fn push_rows(census: &mut CallerCensus, pup_sha256: &str, module: &str, callers: ModuleCallers) {
    for (ordinal, sites) in callers.by_ordinal {
        census.caller.push(CallerRow {
            pup_sha256: pup_sha256.to_string(),
            module: module.to_string(),
            ordinal: usize::from(ordinal),
            sites,
        });
    }
    census.unresolved.push(CallerUnresolvedRow {
        pup_sha256: pup_sha256.to_string(),
        module: module.to_string(),
        sites: callers.unresolved,
    });
    for (nid, ordinal) in callers.reach {
        census.reach.push(ReachRow {
            pup_sha256: pup_sha256.to_string(),
            module: module.to_string(),
            export_nid: u64::from(nid),
            ordinal: usize::from(ordinal),
        });
    }
}

fn merge_existing(output_dir: &Path, tables: &mut CensusTables) -> Result<(), CallerCensusError> {
    let specs = [&CALLER, &CALLER_UNRESOLVED, &REACH];
    let paths: Vec<PathBuf> = specs
        .iter()
        .map(|spec| output_dir.join(spec.file()))
        .collect();
    let present = paths.iter().filter(|path| path.is_file()).count();
    if present == 0 {
        return Ok(());
    }
    if present != paths.len() {
        return Err(CallerCensusError::ExistingPartial {
            path: output_dir.to_path_buf(),
        });
    }
    let pups = crate::lv2_tables::committed_pup_rows()?;
    let valid: BTreeSet<&str> = pups.iter().map(|row| row.pup_sha256.as_str()).collect();
    let existing = CallerCensus {
        caller: read_existing(output_dir, &CALLER, archive::caller_rows)?,
        unresolved: read_existing(
            output_dir,
            &CALLER_UNRESOLVED,
            archive::caller_unresolved_rows,
        )?,
        reach: read_existing(output_dir, &REACH, archive::reach_rows)?,
    };
    tables.census.merge_existing(existing, &valid);
    Ok(())
}

fn read_existing<T>(
    output_dir: &Path,
    spec: &'static cellgov_archive::TableSpec,
    rows: fn(&cellgov_archive::Table) -> Result<Vec<T>, cellgov_archive::ArchiveError>,
) -> Result<Vec<T>, CallerCensusError> {
    let path = output_dir.join(spec.file());
    let text = std::fs::read_to_string(&path)
        .map_err(|source| CallerCensusError::ExistingRead { path, source })?;
    cellgov_archive::parse(spec, &text)
        .and_then(|table| rows(&table))
        .map_err(|source| CallerCensusError::ExistingParse {
            table: spec.name,
            source,
        })
}

fn write_tables(output_dir: &Path, tables: &CensusTables) -> Result<(), CallerCensusError> {
    std::fs::create_dir_all(output_dir).map_err(|source| CallerCensusError::CreateOutput {
        path: output_dir.to_path_buf(),
        source,
    })?;
    let census = &tables.census;
    for (spec, rendered) in [
        (&CALLER, archive::caller_tsv(&census.caller)),
        (
            &CALLER_UNRESOLVED,
            archive::caller_unresolved_tsv(&census.unresolved),
        ),
        (&REACH, archive::reach_tsv(&census.reach)),
    ] {
        let text = rendered.map_err(|source| CallerCensusError::Render {
            table: spec.name,
            source,
        })?;
        let path = output_dir.join(spec.file());
        let parent = path
            .parent()
            .ok_or_else(|| CallerCensusError::OutputParent { path: path.clone() })?;
        std::fs::create_dir_all(parent).map_err(|source| CallerCensusError::CreateOutput {
            path: parent.to_path_buf(),
            source,
        })?;
        std::fs::write(&path, text).map_err(|source| CallerCensusError::Write { path, source })?;
    }
    Ok(())
}

#[cfg(test)]
#[path = "tests/caller_census_tests.rs"]
mod tests;
