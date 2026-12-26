//! The regions of the flash device that hold the volumes beside
//! `/dev_flash`.
//!
//! The reference console's registration of the flash device gives each
//! size.
//!
//! Facts: `lv2.fat.mount.flash_device_digit`, `lv2.fat.mount.flash_device_id`,
//! `lv2.fat.mount.flash2_device`, `lv2.fat.mount.flash3_device`.

/// The region of the flash device that the shell mounts as `/dev_flash2`.
///
/// The shell gives the kernel the device name `CELL_FS_IOS:BUILTIN_FLASH`
/// and the number 2. The number plus 1 goes to the bits 32 to 39 of the
/// device id [OFW-4.93 lv2_kernel a:0x80000000002A28A4-0x80000000002A28D4],
/// and CellGov's run of the 4.93 kernel then reads the boot sector from this
/// region. The name `CELL_FS_IOS:BUILTIN_FLSH2` gives the same id
/// [OFW-4.93 lv2_kernel a:0x80000000002A28E0-0x80000000002A2908].
pub const DEV_FLASH2_REGION: u64 = 3;

/// The sectors of [`DEV_FLASH2_REGION`] at firmware 4.93.
pub const DEV_FLASH2_REGION_SECTORS: u64 = 0x8000;

/// The region of the flash device that the shell mounts as `/dev_flash3`,
/// with the number 3 of the same device name.
pub const DEV_FLASH3_REGION: u64 = 4;

/// The sectors of [`DEV_FLASH3_REGION`] at firmware 4.93.
pub const DEV_FLASH3_REGION_SECTORS: u64 = 0x400;

#[cfg(test)]
#[path = "tests/flash_region_tests.rs"]
mod tests;
