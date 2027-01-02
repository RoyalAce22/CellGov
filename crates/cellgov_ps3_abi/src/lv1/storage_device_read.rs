//! lv1's read of one of the storage devices 0 to 6 through `storage_read`
//! (hypercall 245): the checks of the shared read method, the request tag,
//! and the status of a completed request.
//!
//! The disk, device 3, holds the requests of the flash device, device 4,
//! beside its own. So the two devices share the tags.
//!
//! Facts: `topic:lv1.storage.device_read`, `topic:lv1.storage.device_request`,
//! `topic:lv1.storage.device_completion`.

use super::status::{LV1_BUSY, LV1_DENIED_BY_POLICY, LV1_ILLEGAL_PARAMETER_VALUE, LV1_NO_ENTRY};
use super::storage_region_acl::{AccessList, DeviceAccess, GAME_OS};
use super::storage_registration::{StorageDevice, StorageRegion};

/// The id of the disk on the storage bus.
///
/// Facts: `topic:lv1.storage.device_read`.
pub const DISK_DEVICE_ID: u64 = 3;

/// The id of the flash device on the storage bus. lv1 keeps its sectors in
/// a region of the disk.
pub const FLASH_DEVICE_ID: u64 = 4;

/// The region of the flash device that the LV2 kernel mounts as
/// `/dev_flash`.
///
/// CellGov's run of the 4.93 kernel reads the boot sector from this region.
pub const DEV_FLASH_REGION: u64 = 2;

/// The sectors of [`DEV_FLASH_REGION`] at firmware 4.93.
///
/// The reference console's registration of the flash device gives them.
pub const DEV_FLASH_REGION_SECTORS: u64 = 0x6_3E00;

/// The flag bits that the read method refuses
/// [OFW-4.93 lv1 a:0x2551C8-0x2551E4].
pub const DEVICE_READ_RESERVED_FLAGS: u64 = 0xFFFF_FFFE_00FF_FFD9;

/// The flag bit with which the read method counts each region of the
/// device's list, and makes no access check
/// [OFW-4.93 lv1 a:0x255028-0x255038] [OFW-4.93 lv1 a:0x255060-0x255064].
pub const DEVICE_READ_ALL_REGIONS_FLAG: u64 = 1 << 32;

/// The flag bit with which the read method makes no access check
/// [OFW-4.93 lv1 a:0x254FC8] [OFW-4.93 lv1 a:0x255024].
pub const DEVICE_READ_NO_ACCESS_CHECK_FLAG: u64 = 1 << 1;

/// The flag bit with which the disk's controller can send the transfer
/// through storage device 0 [OFW-4.93 lv1 a:0x26E4BC-0x26E4D8]
/// [OFW-4.93 lv1 a:0x2662B0-0x26648C].
///
/// CellGov's run of the 4.93 kernel sets it in the read of the boot sector
/// of `/dev_flash`.
pub const DEVICE_READ_THROUGH_DEVICE_0_FLAG: u64 = 1 << 2;

/// Whether the kernel's read of a volume of storage device `device` has
/// [`DEVICE_READ_THROUGH_DEVICE_0_FLAG`] set.
///
/// The kernel's file system driver takes the bytes that such a read gives
/// as the plain volume. The driver of `/dev_hdd0` reads the disk with no
/// flag, and compares the bytes with those of a superblock.
///
/// Facts: `lv2.ufs.mount.probe_flags`, `lv2.ufs.mount.magic`.
pub const fn kernel_reads_through_device_0(device: u64) -> bool {
    device == FLASH_DEVICE_ID
}

/// The status of a read of a region that the device does not hold:
/// `LV1_NO_ENTRY` (-6) [OFW-4.93 lv1 a:0x2550B4] [OFW-4.93 lv1 a:0x25B6C8].
pub const DEVICE_READ_NO_REGION_STATUS: i64 = LV1_NO_ENTRY;

/// The status of a read whose sectors end past the region, or whose flags
/// set a bit of [`DEVICE_READ_RESERVED_FLAGS`]:
/// `LV1_ILLEGAL_PARAMETER_VALUE` (-17) [OFW-4.93 lv1 a:0x255228]
/// [OFW-4.93 lv1 a:0x2551CC].
pub const DEVICE_READ_BAD_REQUEST_STATUS: i64 = LV1_ILLEGAL_PARAMETER_VALUE;

/// The status of a read of a region that the partition may not read:
/// `LV1_DENIED_BY_POLICY` (-4). The read method and the write method call
/// one access check [OFW-4.93 lv1 a:0x255140-0x25518C]
/// [OFW-4.93 lv1 a:0x254E80-0x254EA0].
///
/// [PS3DEVWIKI-HV-RE s:Region_Access_Protection] A storage access that the region ACLs deny returns LV1_DENIED_BY_POLICY.
pub const DEVICE_READ_DENIED_STATUS: i64 = LV1_DENIED_BY_POLICY;

/// The number of request tags of a storage device
/// [OFW-4.93 lv1 a:0x25398C-0x2539CC].
pub const DEVICE_REQUEST_TAGS: u8 = 16;

/// The status of a read while requests hold every tag: `LV1_BUSY` (-9)
/// [OFW-4.93 lv1 a:0x2539C8].
pub const DEVICE_REQUEST_TAGS_FULL_STATUS: i64 = LV1_BUSY;

/// The status of a read whose buffer is at logical partition address 0:
/// `LV1_ILLEGAL_PARAMETER_VALUE` (-17) [OFW-4.93 lv1 a:0x26E808].
pub const DEVICE_READ_NULL_BUFFER_STATUS: i64 = LV1_ILLEGAL_PARAMETER_VALUE;

/// The bit that a tag of the flash device carries inside lv1
/// [OFW-4.93 lv1 a:0x253B5C-0x253B98].
///
/// lv1 clears the bit when the disk takes the request
/// [OFW-4.93 lv1 a:0x2573D0-0x2573E8].
pub const FLASH_REQUEST_TAG_BIT: u64 = 1 << 63;

/// The status of a request that the disk completes with no error
/// [OFW-4.93 lv1 a:0x270B04-0x270B50] [OFW-4.93 lv1 a:0x26EA84].
pub const DEVICE_COMPLETION_STATUS: u64 = 0;

/// The bit of a region's first access entry that hides the region from the
/// partition's region ids, unless all the rights bits are set
/// [OFW-4.93 lv1 a:0x25B14C-0x25B168].
const HIDDEN_REGION_RIGHT: u64 = 8;

/// The right to read. The read method asks the access check for the rights
/// in its flags plus this bit [OFW-4.93 lv1 a:0x255178-0x255180].
const READ_RIGHT: u64 = 1;

/// The answer of the checks of the read method, or of the write method.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceTransferCheck {
    /// lv1 returns this status, and makes no request.
    Refused(i64),
    /// The request goes to the device.
    Accepted,
}

/// The access list of the region that the partition names `region`: the
/// region of that index among those that lv1 does not hide.
fn counted_region(access: &DeviceAccess, region: u64) -> Option<&'static AccessList> {
    let hides = |list: &AccessList| {
        let rights = list[0].map_or(0, |entry| entry.rights);
        rights != u64::MAX && rights & HIDDEN_REGION_RIGHT != 0
    };
    let index = usize::try_from(region).ok()?;
    let regions: &'static [AccessList] = access.regions;
    regions.iter().filter(|list| !hides(list)).nth(index)
}

/// The region that the partition names `region`, with its access list.
pub(super) fn region_and_access(
    device: &StorageDevice,
    access: &DeviceAccess,
    region: u64,
) -> Option<(&'static StorageRegion, &'static AccessList)> {
    let index = usize::try_from(region).ok()?;
    let regions: &'static [StorageRegion] = device.regions;
    regions.get(index).zip(counted_region(access, region))
}

/// Whether an entry of `list` gives the game OS partition the right `right`.
pub(super) fn gives_game_os(list: &AccessList, right: u64) -> bool {
    list.iter()
        .flatten()
        .any(|entry| entry.laid == GAME_OS && entry.rights & right != 0)
}

/// The checks of the read method for a read by the game OS partition of
/// `count` sectors from the sector `start` of `region`, in lv1's order.
///
/// `flags` must not set [`DEVICE_READ_ALL_REGIONS_FLAG`], which changes how
/// lv1 counts the regions.
///
/// The model makes these assumptions:
/// - An entry with the right to read is enough for any `flags`. No image
///   read covers lv1's comparison of the rights.
/// - lv1 looks at the access entries. It passes each partition when bit 0 of
///   `sys.ac.misc` is set in its settings table, or when the repository of
///   partition 1 holds the node `ios.ata.region0.access`. The model assumes
///   that neither is true. No source gives the settings of lv1's loader.
///
/// lv1 refuses these reads:
/// 1. a region that the device does not hold gets
///    [`DEVICE_READ_NO_REGION_STATUS`];
/// 2. a region that the partition may not read gets
///    [`DEVICE_READ_DENIED_STATUS`], unless `flags` sets
///    [`DEVICE_READ_NO_ACCESS_CHECK_FLAG`];
/// 3. sectors past the region, or a bit of [`DEVICE_READ_RESERVED_FLAGS`],
///    get [`DEVICE_READ_BAD_REQUEST_STATUS`].
///
/// Facts: `topic:lv1.storage.device_read`.
pub fn device_read_check(
    device: &StorageDevice,
    access: &DeviceAccess,
    region: u64,
    start: u64,
    count: u64,
    flags: u64,
) -> DeviceTransferCheck {
    let Some((extent, list)) = region_and_access(device, access, region) else {
        return DeviceTransferCheck::Refused(DEVICE_READ_NO_REGION_STATUS);
    };
    if flags & DEVICE_READ_NO_ACCESS_CHECK_FLAG == 0 && !gives_game_os(list, READ_RIGHT) {
        return DeviceTransferCheck::Refused(DEVICE_READ_DENIED_STATUS);
    }
    if !extent.holds(start, count) || flags & DEVICE_READ_RESERVED_FLAGS != 0 {
        return DeviceTransferCheck::Refused(DEVICE_READ_BAD_REQUEST_STATUS);
    }
    DeviceTransferCheck::Accepted
}

#[cfg(test)]
#[path = "tests/storage/storage_device_read_tests.rs"]
mod tests;
