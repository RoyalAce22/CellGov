//! Which dev_flash entries an install drops before they reach disk.

use cellgov_ps3_abi::format::dev_flash::FLASH_MOUNT;

use crate::tar;

/// dev_flash subtrees for the PS1, PS2 and PSP emulators.
const PRUNED_DEV_FLASH_DIRS: [&str; 3] = ["ps1emu/", "ps2emu/", "pspemu/"];

/// Whether an inner dev_flash entry is dropped at install time.
///
/// Use the destination from [`tar::route_entry_path`], which normalizes
/// the package prefix and leading slash.
pub(super) fn is_install_excluded(entry_name: &str) -> bool {
    let Some(routed) = tar::route_entry_path(entry_name) else {
        return false;
    };
    let Some(rel) = routed
        .strip_prefix(FLASH_MOUNT)
        .and_then(|r| r.strip_prefix('/'))
    else {
        return false;
    };
    PRUNED_DEV_FLASH_DIRS.iter().any(|d| rel.starts_with(d))
}

#[cfg(test)]
#[path = "tests/prune_tests.rs"]
mod tests;
