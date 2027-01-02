//! lv1's write of one of the storage devices 0 to 6 through `storage_write`
//! (hypercall 246): the checks of the shared write method.
//!
//! [`super::storage`] holds the statuses of the method. A write takes its tag
//! and completes as a read does; see [`super::storage_device_read`].
//!
//! Facts: `topic:lv1.storage.device_write`.

use super::storage::{
    STORAGE_WRITE_BAD_FLAGS_STATUS, STORAGE_WRITE_DENIED_STATUS, STORAGE_WRITE_NO_REGION_STATUS,
    STORAGE_WRITE_RESERVED_FLAGS, STORAGE_WRITE_SKIP_ACCESS_CHECK_FLAGS,
};
use super::storage_device_read::{gives_game_os, region_and_access, DeviceTransferCheck};
use super::storage_region_acl::DeviceAccess;
use super::storage_registration::StorageDevice;

/// The flag bit that says "write" between lv1's own functions. The disk
/// sets it in each write, whatever the caller gave
/// [OFW-4.93 lv1 a:0x25708C-0x2570A4].
pub const DEVICE_WRITE_FLAG: u64 = 1 << 3;

/// The flag bits with which the write method counts each region of the
/// device's list, the hidden ones too, and makes no access check
/// [OFW-4.93 lv1 a:0x254D10-0x254D28] [OFW-4.93 lv1 a:0x254D7C-0x254DB4]
/// [OFW-4.93 lv1 a:0x254E04].
///
/// The read method does not count the hidden regions for bit 1.
pub const DEVICE_WRITE_ALL_REGIONS_FLAGS: u64 = STORAGE_WRITE_SKIP_ACCESS_CHECK_FLAGS;

/// The status of a write whose sectors end past the region:
/// `LV1_ILLEGAL_PARAMETER_VALUE` (-17) [OFW-4.93 lv1 a:0x254F34-0x254F48].
pub const DEVICE_WRITE_PAST_REGION_STATUS: i64 = STORAGE_WRITE_BAD_FLAGS_STATUS;

/// The right to write. The write method asks the access check for the rights
/// in its flags plus this bit [OFW-4.93 lv1 a:0x254E90-0x254E94].
const WRITE_RIGHT: u64 = 2;

/// The checks of the write method for a write by the game OS partition of
/// `count` sectors from the sector `start` of `region`, in lv1's order.
///
/// `flags` must not set a bit of [`DEVICE_WRITE_ALL_REGIONS_FLAGS`]. Each of
/// them changes how lv1 counts the regions.
///
/// The model makes these assumptions:
/// - An entry with the right to write is enough for any `flags`. No image
///   read covers lv1's comparison of the rights.
/// - lv1 looks at the access entries, as
///   [`device_read_check`](super::storage_device_read::device_read_check)
///   says.
///
/// lv1 refuses these writes:
/// 1. a region that the device does not hold gets
///    [`STORAGE_WRITE_NO_REGION_STATUS`];
/// 2. a region that the partition may not write gets
///    [`STORAGE_WRITE_DENIED_STATUS`];
/// 3. a bit of [`STORAGE_WRITE_RESERVED_FLAGS`] gets
///    [`STORAGE_WRITE_BAD_FLAGS_STATUS`];
/// 4. sectors past the region get [`DEVICE_WRITE_PAST_REGION_STATUS`].
///
/// Facts: `topic:lv1.storage.device_write`.
pub fn device_write_check(
    device: &StorageDevice,
    access: &DeviceAccess,
    region: u64,
    start: u64,
    count: u64,
    flags: u64,
) -> DeviceTransferCheck {
    let Some((extent, list)) = region_and_access(device, access, region) else {
        return DeviceTransferCheck::Refused(STORAGE_WRITE_NO_REGION_STATUS);
    };
    if !gives_game_os(list, WRITE_RIGHT) {
        return DeviceTransferCheck::Refused(STORAGE_WRITE_DENIED_STATUS);
    }
    if flags & STORAGE_WRITE_RESERVED_FLAGS != 0 {
        return DeviceTransferCheck::Refused(STORAGE_WRITE_BAD_FLAGS_STATUS);
    }
    if !extent.holds(start, count) {
        return DeviceTransferCheck::Refused(DEVICE_WRITE_PAST_REGION_STATUS);
    }
    DeviceTransferCheck::Accepted
}

#[cfg(test)]
#[path = "tests/storage/storage_device_write_tests.rs"]
mod tests;
