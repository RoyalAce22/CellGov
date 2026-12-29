//! The region of the disk, storage device 3, that holds `/dev_hdd0`.
//!
//! The reference console's registration of the disk gives the size.
//!
//! Facts: `lv2.ufs.mount.hdd0_device_id`, `lv2.ufs.mount.shell_arguments`.

/// The region that the shell mounts as `/dev_hdd0`.
///
/// CellGov's run of the 4.93 kernel reads the superblock from this region of
/// [`DISK_DEVICE_ID`](super::storage_device_read::DISK_DEVICE_ID), for the
/// device name and the number of the shell's mount.
pub const DEV_HDD0_REGION: u64 = 1;

/// The sectors of [`DEV_HDD0_REGION`] at firmware 4.93.
pub const DEV_HDD0_REGION_SECTORS: u64 = 0x0DB1_4B90;

#[cfg(test)]
#[path = "tests/disk_region_tests.rs"]
mod tests;
