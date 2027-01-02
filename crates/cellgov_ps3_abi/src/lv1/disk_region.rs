//! The regions of the disk, storage device 3, that hold `/dev_hdd0` and
//! `/dev_hdd1`.
//!
//! The reference console's registration of the disk gives the sizes.
//!
//! Facts: `lv2.ufs.mount.hdd0_device_id`, `lv2.ufs.mount.shell_arguments`,
//! `vsh.hdd1.mount_arguments`.

/// The region that the shell mounts as `/dev_hdd0`.
///
/// No boot of an unchanged kernel reaches the disk. The
/// `dev_hdd0_volume_firmware` test changes the 4.93 kernel so that its mount
/// of `/dev_flash` names the disk. That kernel reads the superblock from this
/// region of [`DISK_DEVICE_ID`](super::storage_device_read::DISK_DEVICE_ID).
pub const DEV_HDD0_REGION: u64 = 1;

/// The sectors of [`DEV_HDD0_REGION`] at firmware 4.93.
pub const DEV_HDD0_REGION_SECTORS: u64 = 0x0DB1_4B90;

/// The region that the shell mounts as `/dev_hdd1`.
///
/// The `dev_hdd0_volume_firmware` test changes the 4.93 kernel so that its
/// mount of `/dev_flash` takes the arguments of that mount. That kernel reads
/// the volume from this region of
/// [`DISK_DEVICE_ID`](super::storage_device_read::DISK_DEVICE_ID).
pub const DEV_HDD1_REGION: u64 = 2;

/// The sectors of [`DEV_HDD1_REGION`] at firmware 4.93.
pub const DEV_HDD1_REGION_SECTORS: u64 = 0x003F_FFF8;

#[cfg(test)]
#[path = "tests/storage/disk_region_tests.rs"]
mod tests;
