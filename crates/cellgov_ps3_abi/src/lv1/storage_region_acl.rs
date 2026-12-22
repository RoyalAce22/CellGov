//! lv1's `storage_get_region_acl` (hypercall 253): the access entries of
//! the regions of a storage device, and the statuses of the calls that
//! lv1 refuses.
//!
//! The region id is the index of the region in lv1's list. On device 3
//! that index is not the region number of the game OS partition's
//! repository nodes.
//!
//! Facts: `docs/reference/facts/lv1/storage.md`, section
//! `storage_get_region_acl`.

use super::status::{LV1_CONDITION_NOT_SATISFIED, LV1_ILLEGAL_PARAMETER_VALUE, LV1_NO_ENTRY};

/// The ID in the microtest suite of the console capture of the access
/// entries of each region of the storage devices.
pub const REGION_ACL_CAPTURE: &str = "lv1_storage_get_region_acl";

/// The handler of hypercall 253 in one firmware's lv1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RegionAclHandler {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The address of the `storage_get_region_acl` handler.
    pub handler: u32,
}

/// Each firmware whose lv1 image shows the handler, ascending.
///
/// The address is the entry of hypercall 253 in the live 4.93 hypercall
/// table ([`super::table::LIVE_TABLE_HANDLERS`]).
pub const REGION_ACL_HANDLERS: &[RegionAclHandler] = &[RegionAclHandler {
    firmware: "4.93",
    handler: 0x30_8E5C,
}];

/// The handler of the firmware version `firmware`, or `None` when no lv1
/// image read shows it.
pub fn region_acl_handler(firmware: &str) -> Option<&'static RegionAclHandler> {
    REGION_ACL_HANDLERS
        .iter()
        .find(|handler| handler.firmware == firmware)
}

/// The index of the policy table's entry that the core asks
/// [OFW-4.93 lv1 a:0x2516D0].
pub const REGION_ACL_POLICY_INDEX: u64 = 4;

/// The command that the core asks the policy for
/// [OFW-4.93 lv1 a:0x2516D8].
pub const REGION_ACL_POLICY_COMMAND: u64 = 1;

/// The right that the deciding policy record must hold
/// [OFW-4.93 lv1 a:0x2516E0].
pub const REGION_ACL_POLICY_RIGHT: u64 = 1;

/// The status of a call for a device whose slot 42 answers false:
/// `LV1_CONDITION_NOT_SATISFIED` (-16) [OFW-4.93 lv1 a:0x253928].
pub const REGION_ACL_NOT_ACCESSIBLE_STATUS: i64 = LV1_CONDITION_NOT_SATISFIED;

/// The highest region id that the manager's function takes
/// [OFW-4.93 lv1 a:0x25B54C].
pub const REGION_ID_MAX: u64 = 7;

/// The status of a region id above [`REGION_ID_MAX`]:
/// `LV1_ILLEGAL_PARAMETER_VALUE` (-17) [OFW-4.93 lv1 a:0x25B558].
pub const REGION_ACL_BAD_REGION_STATUS: i64 = LV1_ILLEGAL_PARAMETER_VALUE;

/// The status of a region id past the end of the list, and of an entry
/// index that names no used entry: `LV1_NO_ENTRY` (-6)
/// [OFW-4.93 lv1 a:0x25B590] [OFW-4.93 lv1 a:0x25D4B4].
pub const REGION_ACL_NO_ENTRY_STATUS: i64 = LV1_NO_ENTRY;

/// The number of access entries of a region object
/// [OFW-4.93 lv1 a:0x25D480].
pub const ACCESS_ENTRIES: usize = 8;

/// One used access entry of a region.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AccessEntry {
    /// The `ss.laid` value of the partition that the entry names.
    pub laid: u64,
    /// The rights that the entry gives.
    pub rights: u64,
}

/// The access entries of one region, in index order. `None` is an entry
/// whose used byte is 0.
pub type AccessList = [Option<AccessEntry>; ACCESS_ENTRIES];

/// The access lists of the regions of one storage device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeviceAccess {
    /// The device id on the storage bus.
    pub id: u64,
    /// The access list of each region, in the order of the region
    /// manager's list.
    pub regions: &'static [AccessList],
}

/// The access lists of one firmware's storage devices after boot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RegionAccessLists {
    /// The firmware versions.
    pub firmware: &'static [&'static str],
    /// Each device whose slot 42 answers true, ascending by id.
    pub devices: &'static [DeviceAccess],
}

impl RegionAccessLists {
    /// The device of id `id`, or `None` when the table holds no such
    /// device.
    pub fn device(&self, id: u64) -> Option<&'static DeviceAccess> {
        self.devices.iter().find(|device| device.id == id)
    }
}

/// An entry of a used byte of 1 that holds no partition and no right.
const BLANK: Option<AccessEntry> = Some(AccessEntry { laid: 0, rights: 0 });

/// An entry for the `ss.laid` value `laid` with the rights `rights`.
const fn entry(laid: u64, rights: u64) -> Option<AccessEntry> {
    Some(AccessEntry { laid, rights })
}

/// The `ss.laid` value of the game OS partition.
const GAME_OS: u64 = 0x1070_0000_0200_0001;

/// The `ss.laid` value that the first entry of each device's first
/// region names.
const FIRST: u64 = 0x1070_0000_0100_0001;

/// The 4.93 access lists of device 1, from `acl.tsv` of
/// [`REGION_ACL_CAPTURE`].
const DEVICE_1_ACCESS: &[AccessList] = &[
    [entry(FIRST, 3), None, None, None, None, None, None, None],
    [entry(FIRST, 3), None, None, None, None, None, None, None],
    [
        entry(FIRST, 3),
        entry(GAME_OS, 3),
        BLANK,
        BLANK,
        BLANK,
        BLANK,
        BLANK,
        BLANK,
    ],
    [
        entry(FIRST, 3),
        entry(GAME_OS, 3),
        BLANK,
        BLANK,
        BLANK,
        BLANK,
        BLANK,
        BLANK,
    ],
];

/// The 4.93 access lists of device 3. The region at index 1 is the
/// region at sector 8.
const DEVICE_3_ACCESS: &[AccessList] = &[
    [entry(FIRST, 3), None, None, None, None, None, None, None],
    [
        entry(FIRST, 0xB),
        entry(GAME_OS, 3),
        BLANK,
        BLANK,
        BLANK,
        BLANK,
        BLANK,
        BLANK,
    ],
    [
        entry(GAME_OS, 3),
        entry(FIRST, 3),
        entry(0x1020_0000_0300_0001, 3),
        BLANK,
        BLANK,
        BLANK,
        BLANK,
        BLANK,
    ],
    [
        entry(GAME_OS, 3),
        entry(FIRST, 3),
        BLANK,
        BLANK,
        BLANK,
        BLANK,
        BLANK,
        BLANK,
    ],
];

/// The 4.93 access lists of device 4.
const DEVICE_4_ACCESS: &[AccessList] = &[
    [entry(FIRST, 3), None, None, None, None, None, None, None],
    [
        entry(FIRST, 3),
        BLANK,
        BLANK,
        BLANK,
        BLANK,
        BLANK,
        BLANK,
        BLANK,
    ],
    [
        entry(GAME_OS, 3),
        entry(FIRST, 3),
        entry(0x1020_0000_0300_0001, 1),
        BLANK,
        BLANK,
        BLANK,
        BLANK,
        BLANK,
    ],
    [
        entry(GAME_OS, 3),
        entry(FIRST, 3),
        BLANK,
        BLANK,
        BLANK,
        BLANK,
        BLANK,
        BLANK,
    ],
    [
        entry(GAME_OS, 3),
        entry(FIRST, 3),
        BLANK,
        BLANK,
        BLANK,
        BLANK,
        BLANK,
        BLANK,
    ],
    [
        entry(GAME_OS, 3),
        entry(FIRST, 3),
        entry(0x1080_0000_0400_0001, 3),
        BLANK,
        BLANK,
        BLANK,
        BLANK,
        BLANK,
    ],
    [
        entry(FIRST, 3),
        BLANK,
        BLANK,
        BLANK,
        BLANK,
        BLANK,
        BLANK,
        BLANK,
    ],
];

/// The access lists whose state a source gives.
///
/// At 4.93 the file `acl.tsv` of [`REGION_ACL_CAPTURE`] gives each
/// entry of each region that the region lists of
/// [`super::storage_region::CREATE_REGION_CAPTURE`] give.
pub const REGION_ACCESS_LISTS: &[RegionAccessLists] = &[RegionAccessLists {
    firmware: &["4.93"],
    devices: &[
        DeviceAccess {
            id: 1,
            regions: DEVICE_1_ACCESS,
        },
        DeviceAccess {
            id: 3,
            regions: DEVICE_3_ACCESS,
        },
        DeviceAccess {
            id: 4,
            regions: DEVICE_4_ACCESS,
        },
    ],
}];

/// The access lists at the firmware version `firmware`, or `None` when
/// no source gives them.
pub fn region_access_lists(firmware: &str) -> Option<&'static RegionAccessLists> {
    REGION_ACCESS_LISTS
        .iter()
        .find(|lists| lists.firmware.contains(&firmware))
}

/// The answer of the manager's function and the entry function.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegionAcl {
    /// lv1 returns this status.
    Refused(i64),
    /// lv1 returns 0 with this entry.
    Entry(AccessEntry),
}

/// The answer for the entry `index` of the region `region` of `device`.
///
/// An empty list gives [`REGION_ACL_NO_ENTRY_STATUS`] for each region id
/// up to [`REGION_ID_MAX`]. The manager's function then loads 0 through
/// the empty head [OFW-4.93 lv1 a:0x25B564-0x25B5A0].
///
/// Facts: `docs/reference/facts/lv1/storage.md`, section
/// `storage_get_region_acl`.
pub fn region_acl(device: &DeviceAccess, region: u64, index: u64) -> RegionAcl {
    if region > REGION_ID_MAX {
        return RegionAcl::Refused(REGION_ACL_BAD_REGION_STATUS);
    }
    if device.regions.is_empty() {
        return RegionAcl::Refused(REGION_ACL_NO_ENTRY_STATUS);
    }
    let used = usize::try_from(region)
        .ok()
        .and_then(|region| device.regions.get(region))
        .zip(usize::try_from(index).ok())
        .and_then(|(list, index)| list.get(index).copied().flatten());
    match used {
        Some(entry) => RegionAcl::Entry(entry),
        None => RegionAcl::Refused(REGION_ACL_NO_ENTRY_STATUS),
    }
}

#[cfg(test)]
#[path = "tests/storage_region_acl_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/storage_region_acl_console_tests.rs"]
mod console_tests;
