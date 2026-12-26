//! Sorts the entries of a PUP's `update_files` TAR by what an install does
//! with them.

#![cfg_attr(
    not(feature = "decrypt"),
    allow(
        dead_code,
        reason = "only the gated installer sorts a TAR; the feature-on build lints this"
    )
)]

use cellgov_ps3_abi::format::core_os::CORE_OS_PACKAGE_NAME;
use cellgov_ps3_abi::format::dev_flash::{DEV_FLASH3_PACKAGE_PREFIX, FLASH_PACKAGE_PREFIX};

use super::error::FirmwareInstallError;
use crate::tar::TarEntry;

/// The start of the name of each entry that holds no file of a flash mount:
/// the firmware of other devices, and the data of the update itself.
const OTHER_PREFIXES: [&str; 8] = [
    "BDIT_FIRMWARE_PACKAGE",
    "BDPT_FIRMWARE_PACKAGE",
    "BLUETOOTH_FIRMWARE",
    "MULTI_CARD_FIRMWARE",
    "RL_FOR_PACKAGE",
    "RL_FOR_PROGRAM",
    "SYS_CON_FIRMWARE",
    "UPL.xml",
];

/// The entries of an `update_files` TAR, each list in archive order.
#[derive(Debug)]
pub(super) struct OuterPackages<'a> {
    /// The packages of `/dev_flash`, at least one.
    pub dev_flash: Vec<&'a TarEntry>,
    /// The packages of `/dev_flash3`.
    pub dev_flash3: Vec<&'a TarEntry>,
    /// The bare name of each entry that holds no file for an install.
    pub not_installed: Vec<String>,
    /// The bare name of each entry that no rule covers. An install does not
    /// open it.
    pub unknown: Vec<String>,
}

impl<'a> OuterPackages<'a> {
    /// Sorts `outer`. No list holds the CoreOS package, because the unpack of
    /// that package has its own report.
    ///
    /// # Errors
    ///
    /// Returns [`FirmwareInstallError::NoDevFlashPackages`] if no entry holds
    /// files of `/dev_flash`.
    pub fn sort(outer: &'a [TarEntry]) -> Result<Self, FirmwareInstallError> {
        let mut sorted = Self {
            dev_flash: Vec::new(),
            dev_flash3: Vec::new(),
            not_installed: Vec::new(),
            unknown: Vec::new(),
        };
        for entry in outer {
            let name = bare_name(&entry.name);
            if name.starts_with(FLASH_PACKAGE_PREFIX) {
                sorted.dev_flash.push(entry);
            } else if name.starts_with(DEV_FLASH3_PACKAGE_PREFIX) {
                sorted.dev_flash3.push(entry);
            } else if OTHER_PREFIXES.iter().any(|prefix| name.starts_with(prefix)) {
                sorted.not_installed.push(name.to_owned());
            } else if name != CORE_OS_PACKAGE_NAME {
                sorted.unknown.push(name.to_owned());
            }
        }
        if sorted.dev_flash.is_empty() {
            return Err(FirmwareInstallError::NoDevFlashPackages);
        }
        Ok(sorted)
    }
}

/// `name` without the directories before it.
pub(super) fn bare_name(name: &str) -> &str {
    name.rsplit('/').next().unwrap_or(name)
}

#[cfg(test)]
#[path = "tests/packages_tests.rs"]
mod tests;
