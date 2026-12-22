//! Checks module names against the retail firmware list in [`cellgov_ps3_abi::format::dev_flash`].

use cellgov_ps3_abi::format::dev_flash::FIRMWARE_MODULE_STEMS;

/// Returns whether retail firmware ships a module with this stem.
pub(super) fn is_known_firmware_stem(stem: &str) -> bool {
    FIRMWARE_MODULE_STEMS.binary_search(&stem).is_ok()
}

#[cfg(test)]
#[path = "tests/firmware_modules_tests.rs"]
mod tests;
