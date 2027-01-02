//! Resolves a boot selection into a composition and its plan.

use std::path::Path;

use cellgov_compare::BootOverrides;

use crate::composition::{banner, compose_boot, BootComposition, ComposeError, ComposeInputs};
use crate::game;
use cellgov_boot::compose::ResolvedPlan;

use crate::cli::env::parse_env_bool;
use crate::cli::exit::CommandError;
use crate::commands::boot::BootSelection;

/// Set to `1` by synthetic harnesses (e.g. the microtest suite) to
/// suppress the auto-default.
pub(crate) const DISABLE_DEFAULT_ENV: &str = crate::env_vars::NO_FIRMWARE_DIR;

#[derive(Debug, thiserror::Error)]
pub(crate) enum CompositionResolutionError {
    #[error(transparent)]
    Compose(#[from] ComposeError),
    #[error(transparent)]
    Command(#[from] CommandError),
}

impl CompositionResolutionError {
    pub(super) fn into_boot_command_error(self) -> CommandError {
        match self {
            Self::Compose(error) => CommandError::failed(format!("boot: {error}")),
            Self::Command(error) => error,
        }
    }
}

/// Resolves the selection and prints its banner before the boot starts.
pub(crate) fn resolve_composition(
    selection: &BootSelection,
    vfs_root: &Path,
    title: &cellgov_boot::manifest::TitleManifest,
    overrides: BootOverrides,
) -> Result<BootComposition, CommandError> {
    let composition = try_resolve_composition(selection, vfs_root, title, overrides)
        .map_err(CompositionResolutionError::into_boot_command_error)?;
    Ok(composition)
}

/// Resolves a boot selection and returns a typed refusal.
///
/// The selection banner includes every override that the boot applies.
/// The banner prints only after composition succeeds.
///
/// # Errors
///
/// - Returns [`CompositionResolutionError::Compose`] if composition fails.
/// - Returns [`CompositionResolutionError::Command`] if [`DISABLE_DEFAULT_ENV`]
///   holds no boolean.
pub(crate) fn try_resolve_composition(
    selection: &BootSelection,
    vfs_root: &Path,
    title: &cellgov_boot::manifest::TitleManifest,
    overrides: BootOverrides,
) -> Result<BootComposition, CompositionResolutionError> {
    if let Some(explicit) = &selection.firmware_dir {
        if !explicit.is_dir() {
            return Err(ComposeError::FirmwareDirectory {
                path: explicit.display().to_string(),
            }
            .into());
        }
    }
    let install_root = crate::cli::keys::install_root_of(vfs_root);
    let mut composition = compose_boot(&ComposeInputs {
        title,
        vfs_root,
        install_root: &install_root,
        fw: selection.fw.as_deref(),
        game_ver: selection.game_ver.as_deref(),
        firmware_dir: selection.firmware_dir.as_deref(),
        no_firmware: parse_env_bool(DISABLE_DEFAULT_ENV)?,
    })
    .map_err(ComposeError::from)?;
    composition.identity.overrides = overrides;
    for line in banner::render(title, &composition) {
        crate::boot_log::err_line(crate::boot_log::Level::Info, &line);
    }
    for line in banner::render_firmware_notes(&composition.understated_firmware) {
        crate::boot_log::warn_line(&line);
    }
    // The parent process reads this line to identify the composition.
    match composition.identity.render_sentinel_line() {
        Ok(line) => crate::boot_log::err_line(crate::boot_log::Level::Debug, &line),
        Err(error) => {
            return Err(ComposeError::IdentityRender {
                message: error.to_string(),
            }
            .into())
        }
    }
    Ok(composition)
}

/// [`cellgov_boot::compose::firmware_module_dir`] as the string the
/// firmware loader takes.
///
/// # Errors
///
/// Returns an error if the module path is not valid UTF-8.
pub(crate) fn firmware_module_dir(
    composition: &BootComposition,
) -> Result<Option<String>, CommandError> {
    let Some(dir) = cellgov_boot::compose::firmware_module_dir(composition) else {
        return Ok(None);
    };
    let dir = dir.to_str().ok_or_else(|| {
        CommandError::failed(format!(
            "boot: firmware module directory {} is not valid UTF-8",
            dir.display()
        ))
    })?;
    Ok(Some(dir.to_string()))
}

/// The plan as the bench and run paths take it.
pub(crate) fn anchor_plan(plan: &ResolvedPlan) -> game::AnchorPlan<'_> {
    game::AnchorPlan {
        cell: plan.cell.as_ref(),
        max_steps: plan.max_steps,
        checkpoint: plan.checkpoint,
    }
}

/// Returns the default step cap as a step count for comparison with the boot anchor.
///
/// # Errors
///
/// Returns an error if the cap does not fit `usize`.
pub(crate) fn plan_max_steps(
    plan: &ResolvedPlan,
    title: &cellgov_boot::manifest::TitleManifest,
) -> Result<usize, CommandError> {
    plan.max_steps_usize().ok_or_else(|| {
        CommandError::failed(format!(
            "{}: bench_max_steps {} does not fit this host's usize",
            title.name(),
            plan.max_steps
        ))
    })
}

#[cfg(test)]
#[path = "tests/composition_wiring_tests.rs"]
mod composition_wiring_tests;
