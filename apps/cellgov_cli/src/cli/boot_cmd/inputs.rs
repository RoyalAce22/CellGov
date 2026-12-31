//! The inputs one boot resolves: the title, its composition and the loaded executable.

use std::path::{Path, PathBuf};

use cellgov_compare::BootOverrides;

use crate::composition::BootComposition;

use crate::cli::exit::CommandError;
use crate::cli::parse::{BootSelection, TitleSelector};
use crate::cli::self_load::{LoadPpuImageError, LoadedPpuImage};
use crate::cli::title::resolve_title_manifest;

use super::compose::resolve_composition;

pub(in crate::cli) struct BootInputs {
    pub(in crate::cli) title: cellgov_boot::manifest::TitleManifest,
    pub(in crate::cli) composition: BootComposition,
    pub(in crate::cli) elf_path: String,
    /// Supplies the loaded ELF bytes to `prepare()` to avoid loading the image twice.
    pub(in crate::cli) elf_data: Vec<u8>,
    /// Program authority id from the SELF identification header;
    /// `None` for raw-ELF inputs (boot serves the retail fallback).
    pub(in crate::cli) authority_id: Option<u64>,
    pub(in crate::cli) control_flags1: Option<u32>,
}

impl BootInputs {
    /// The executable, its directories, and each host path that the manifest
    /// gives directly or through an environment variable.
    pub(super) fn host_paths(&self) -> Vec<PathBuf> {
        let elf_path = PathBuf::from(&self.elf_path);
        let content = self.title.content.as_ref();
        let mounts = &self.title.mounts;
        let variables = content
            .and_then(|content| content.override_base_env.as_deref())
            .into_iter()
            .chain(
                mounts
                    .iter()
                    .filter_map(|mount| mount.override_env.as_deref()),
            );
        let mut bases = self.composition.eboot_dirs.clone();
        bases.extend(elf_path.parent().map(Path::to_path_buf));
        bases.extend(variables.filter_map(std::env::var_os).map(PathBuf::from));
        let files: Vec<PathBuf> = content
            .iter()
            .flat_map(|content| &content.files)
            .map(|file| PathBuf::from(&file.host_path))
            .collect();
        let hosts = mounts.iter().filter_map(|mount| mount.host.as_ref());
        let mut paths = vec![elf_path];
        paths.extend(
            bases
                .iter()
                .flat_map(|base| files.iter().map(move |file| base.join(file))),
        );
        paths.extend(bases);
        paths.extend(files);
        paths.extend(hosts.map(PathBuf::from));
        paths
    }
}

pub(in crate::cli) fn resolve_boot_inputs(
    selector: &TitleSelector,
    selection: &BootSelection,
    overrides: BootOverrides,
    vfs_root: &Path,
    explicit_elf: Option<&str>,
    subcmd: &str,
) -> Result<BootInputs, CommandError> {
    let title = resolve_title_manifest(selector, subcmd)?;
    let composition = resolve_composition(selection, vfs_root, &title, overrides)?;
    let (elf_path, image) = match explicit_elf {
        Some(p) => {
            let image = crate::cli::self_load::load_ppu_image_with_title(p, &title, vfs_root)?;
            (p.to_string(), image)
        }
        None => {
            let loaded = crate::cli::self_load::load_ppu_image_walk_candidates(
                &title,
                vfs_root,
                &composition.eboot_dirs,
            );
            let (image, path) = match loaded {
                Ok(loaded) => loaded,
                Err(LoadPpuImageError::NotInstalled(error)) => {
                    eprintln!(
                        "{} title={} ({})",
                        cellgov_compare::witnesses::TITLE_NOT_INSTALLED_SENTINEL,
                        title.name(),
                        error.marker_note()
                    );
                    return Err(CommandError::failed(format!("load ppu image: {error}")));
                }
                Err(LoadPpuImageError::Failed(error)) => return Err(error),
            };
            (forwardable_eboot_path(&path, subcmd)?, image)
        }
    };
    Ok(boot_inputs(title, composition, elf_path, image))
}

/// Resolves the executable for one composed cell.
///
/// The caller supplies the composition and handles composition errors.
///
/// # Errors
///
/// Returns an error when:
///
/// - the dump is absent;
/// - a candidate cannot load;
/// - the command cannot pass the EBOOT path to a child command.
pub(in crate::cli) fn try_resolve_cell_inputs(
    title: cellgov_boot::manifest::TitleManifest,
    composition: BootComposition,
    vfs_root: &Path,
    subcmd: &str,
) -> Result<BootInputs, LoadPpuImageError> {
    let (image, path) = crate::cli::self_load::load_ppu_image_walk_candidates(
        &title,
        vfs_root,
        &composition.eboot_dirs,
    )?;
    let elf_path = forwardable_eboot_path(&path, subcmd)?;
    Ok(boot_inputs(title, composition, elf_path, image))
}

/// A resolved EBOOT path as a child invocation spells it.
fn forwardable_eboot_path(path: &Path, subcmd: &str) -> Result<String, CommandError> {
    path.to_str().map(|s| s.replace('\\', "/")).ok_or_else(|| {
        CommandError::failed(format!(
            "{subcmd}: resolved EBOOT path is not valid UTF-8: {}",
            path.display()
        ))
    })
}

/// Prints the announcement that the suites use to distinguish a boot failure from a missing dump.
fn boot_inputs(
    title: cellgov_boot::manifest::TitleManifest,
    composition: BootComposition,
    elf_path: String,
    image: LoadedPpuImage,
) -> BootInputs {
    // `elf_bytes` counts the loaded ELF, which can differ in size from the source file.
    let announcement = format!(
        "{} title={} eboot={} elf_bytes={}",
        cellgov_compare::witnesses::BOOT_STARTED_SENTINEL,
        title.name(),
        elf_path,
        image.elf_data.len(),
    );
    crate::boot_log::err_line(crate::boot_log::Level::Debug, &announcement);
    BootInputs {
        title,
        composition,
        elf_path,
        elf_data: image.elf_data,
        authority_id: image.authority_id,
        control_flags1: image.control_flags1,
    }
}
