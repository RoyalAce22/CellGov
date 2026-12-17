//! lv1's `storage_get_region_acl` (hypercall 253): the access entries of
//! the regions of a storage device, and the statuses of the calls that
//! lv1 refuses.
//!
//! The facts come from the 4.93 `lv1.self`, decrypted offline and read
//! with `cellgov dev disasm`, and from the console captures
//! [`REGION_ACL_CAPTURE`] and [`super::storage_region::CREATE_REGION_CAPTURE`].
//! The repository holds no byte of lv1, only these facts. The path of a
//! call:
//! 1. The handler, at [OFW-4.93 lv1 a:0x308E5C] in the live table,
//!    zeroes the return slots of r4 and r5. It calls the core with the
//!    caller's partition, r3 to r5 and the two slots' addresses
//!    [OFW-4.93 lv1 a:0x308EF0-0x308F28]. It returns the core's r3
//!    zero-extended [OFW-4.93 lv1 a:0x308F90].
//! 2. The core [OFW-4.93 lv1 a:0x251650] makes the device, ready and
//!    policy checks of `storage_create_region`'s core, in the same
//!    order and with the same statuses
//!    [OFW-4.93 lv1 a:0x251654-0x251748]. The policy query is the same:
//!    entry 4, command 1, right 1 [OFW-4.93 lv1 a:0x2516D0-0x2516E0].
//! 3. The method [OFW-4.93 lv1 a:0x2538B0] asks slot 42 of the device's
//!    virtual table, the method that `storage_create_region` asks. A
//!    false answer gives [`REGION_ACL_NOT_ACCESSIBLE_STATUS`]
//!    [OFW-4.93 lv1 a:0x2538EC-0x253928]. The method takes no lock and
//!    calls the region manager at +144 of the device
//!    [OFW-4.93 lv1 a:0x253954-0x253978].
//! 4. The manager's function [OFW-4.93 lv1 a:0x25B54C] refuses a region
//!    id above [`REGION_ID_MAX`] with [`REGION_ACL_BAD_REGION_STATUS`]
//!    [OFW-4.93 lv1 a:0x25B54C-0x25B560]. It walks its region list
//!    that number of links from the head. A list that ends after the
//!    head gives [`REGION_ACL_NO_ENTRY_STATUS`]
//!    [OFW-4.93 lv1 a:0x25B564-0x25B5A0]. The function does not check
//!    the head for zero, and an empty list gives the same status; see
//!    [`region_acl`].
//!    The function does not pass the caller's partition on.
//! 5. The entry function [OFW-4.93 lv1 a:0x25D478] refuses an entry
//!    index above [`ACCESS_ENTRIES`] - 1, and an entry whose used byte is
//!    0, with [`REGION_ACL_NO_ENTRY_STATUS`]. Otherwise it stores the
//!    entry's `ss.laid` value in the return slot of r4 and its rights in
//!    the return slot of r5, and returns 0
//!    [OFW-4.93 lv1 a:0x25D478-0x25D4B8].
//!
//! A region object holds [`ACCESS_ENTRIES`] access entries of 24 bytes
//! from +88. An entry holds its `ss.laid` value at +0, its rights at +8
//! and its used byte at +16 [OFW-4.93 lv1 a:0x25D478-0x25D4AC].
//!
//! The region id is the index of the region in lv1's list. On device 3
//! that index is not the region number of the game OS partition's
//! repository nodes: lv1's list holds a region at sector 8 that those
//! nodes do not give, at index 1.
//!
//! The 4.93 kernel's call [OFW-4.93 lv2_kernel a:0x80000000000a80c8]
//! passes these inputs
//! [OFW-4.93 lv2_kernel a:0x80000000000a80b8-0x80000000000a80c4]:
//! - r3 = the device id at +152 of the kernel's device object;
//! - r4 and r5 = the r4 and r5 of the kernel function's own caller.
//!
//! On r3 = 0 it stores r4 and r5 at the addresses in its caller's r6
//! and r7 [OFW-4.93 lv2_kernel a:0x80000000000a80e8-0x80000000000a80f0].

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
/// The manager's function does not check the list head for zero. For
/// region 0 it loads the region object from +24 of the head. For the
/// other regions it loads the next link from +8 of the head. A load of 0
/// gives [`REGION_ACL_NO_ENTRY_STATUS`] [OFW-4.93 lv1 a:0x25B564-0x25B5A0].
/// The file `empty_list.tsv` of [`REGION_ACL_CAPTURE`] shows 0 at lv1
/// addresses 8 and 24. So an empty list gives that status for each region
/// id up to [`REGION_ID_MAX`].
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
