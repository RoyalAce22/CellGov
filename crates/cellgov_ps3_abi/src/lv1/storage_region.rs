//! lv1's `storage_create_region` (hypercall 250): the checks that it
//! makes before it writes a device's region table, and the statuses of
//! the calls that it refuses.
//!
//! The facts come from the 4.93 `lv1.self`, decrypted offline and read
//! with `cellgov dev disasm`, and from the console capture
//! [`CREATE_REGION_CAPTURE`]. The repository holds no byte of lv1, only
//! these facts. The path of a call:
//! 1. The handler, at [OFW-4.93 lv1 a:0x3090F4] in the live table,
//!    zeroes the return slots of r4 and r5, HSPRG0 - 0x6A38 and the
//!    doubleword after it. It calls the create core with the caller's
//!    partition, r3 to r7 and the two slots' addresses
//!    [OFW-4.93 lv1 a:0x3091A8-0x3091D8]. It returns the core's r3
//!    zero-extended [OFW-4.93 lv1 a:0x309240].
//! 2. The core [OFW-4.93 lv1 a:0x251A4C] returns
//!    [`CREATE_REGION_NO_DEVICE_STATUS`] for a device id above 6 other
//!    than -1, and for a device whose object pointer at +3816 of the
//!    storage bus object is null [OFW-4.93 lv1 a:0x251A50-0x251AC0]
//!    [OFW-4.93 lv1 a:0x251B60-0x251B64]. For device -1 it uses the
//!    storage bus object [OFW-4.93 lv1 a:0x251BD8-0x251BDC].
//! 3. The core asks the device's ready method, slot 6 of its virtual
//!    table. A false answer gives [`CREATE_REGION_NOT_READY_STATUS`]
//!    [OFW-4.93 lv1 a:0x251AC4-0x251AF8].
//! 4. The core asks lv1's policy check with index
//!    [`CREATE_REGION_POLICY_INDEX`], command
//!    [`CREATE_REGION_POLICY_COMMAND`] and right
//!    [`CREATE_REGION_POLICY_RIGHT`]. A refusal gives
//!    [`CREATE_REGION_DENIED_STATUS`]
//!    [OFW-4.93 lv1 a:0x251ADC-0x251B28]. The capture README of
//!    `lv1_storage_controller_query` gives the steps of the check.
//! 5. The create method [OFW-4.93 lv1 a:0x254A3C] asks slot 42 of the
//!    device's virtual table whether the device takes a new region. A
//!    false answer gives [`CREATE_REGION_NOT_CREATABLE_STATUS`]
//!    [OFW-4.93 lv1 a:0x254A88-0x254AB4].
//! 6. The method takes the lock at +136 of the device, and stores 5 at
//!    +3456. It calls the region manager's create function with the
//!    manager at +144 of the device [OFW-4.93 lv1 a:0x254AB8-0x254B0C].
//!    On a failure it stores the old word at +3456 again
//!    [OFW-4.93 lv1 a:0x254B1C]. On success it keeps the partition at
//!    +3504 and the tag at +3512 [OFW-4.93 lv1 a:0x254B6C-0x254B74].
//!
//! # The region manager's create function
//!
//! The function [OFW-4.93 lv1 a:0x25C584] makes these checks. The first
//! failure is the answer:
//! 1. A start sector below [`REGION_TABLE_BYTES`] divided by the device's
//!    block size gives [`CREATE_REGION_BAD_RANGE_STATUS`]
//!    [OFW-4.93 lv1 a:0x25C598-0x25C5DC]. The block size is at +3464 of
//!    the device.
//! 2. A start sector at or past the size of the first region of the
//!    manager's list gives the same status
//!    [OFW-4.93 lv1 a:0x25C5E0-0x25C5F8].
//! 3. A sector count above that size less the start sector gives the
//!    same status [OFW-4.93 lv1 a:0x25C600-0x25C610].
//! 4. An r6 other than 0 gives the same status
//!    [OFW-4.93 lv1 a:0x25C614-0x25C618].
//! 5. An empty list of free region objects gives
//!    [`CREATE_REGION_NO_FREE_REGION_STATUS`]
//!    [OFW-4.93 lv1 a:0x25C61C-0x25C66C] [OFW-4.93 lv1 a:0x25C788-0x25C78C].
//! 6. A new region that overlaps a region of the list after the first
//!    gives [`CREATE_REGION_OVERLAP_STATUS`], and the function gives the
//!    region object back to the free list
//!    [OFW-4.93 lv1 a:0x25C688-0x25C6D4] [OFW-4.93 lv1 a:0x25C818-0x25C8A4].
//!    The test [OFW-4.93 lv1 a:0x25D434-0x25D474] counts a region that
//!    ends at the start of the other region as an overlap; see
//!    [`regions_overlap`].
//!
//! A region object keeps its start sector at +64 and its sector count
//! at +72 [OFW-4.93 lv1 a:0x25D600] [OFW-4.93 lv1 a:0x25D618]. Its eight
//! access entries start at +88. The new region's first entry gives the
//! call's r7 the rights 3 [OFW-4.93 lv1 a:0x25C6D8-0x25C6E4]
//! [OFW-4.93 lv1 a:0x25D500-0x25D544].
//!
//! After the checks, the function links the region into the list. It
//! builds the device's region table, at most 8 regions under the magic
//! words 0x0FACE0FF and 0xDEADFACE [OFW-4.93 lv1 a:0x25AC5C-0x25AC7C]
//! [OFW-4.93 lv1 a:0x25AE2C-0x25AE30]. It writes the table to the
//! device's first sectors through slot 41 of the device's virtual
//! table [OFW-4.93 lv1 a:0x25AE34-0x25AE9C]. That write gives the
//! request its tag. On success the function stores the region's index
//! in the list in the return slot of r4 [OFW-4.93 lv1 a:0x25C8F4-0x25C938].
//! No read covers the write methods of slot 41.
//!
//! # The state after boot
//!
//! The capture [`CREATE_REGION_CAPTURE`] reads the lv1 state that
//! decides the checks for the game OS partition. [`REGION_MANAGERS`]
//! gives that state:
//! - The policy passes the call: the first record of the table's entry 4
//!   matches the partition's `ss.laid` value and passes command 1.
//! - Slot 42 answers false for devices 0 and 2. It answers true for
//!   devices 1, 3 and 4. For device 3 the method tests the byte at
//!   +7904, which is 0.
//! - Each device's region list and its count of free region objects.
//! - The storage bus object's region list is empty, and its block size
//!   at +3464 is 0.
//!
//! The 4.93 kernel's call [OFW-4.93 lv2_kernel a:0x80000000000aa7b0]
//! passes these inputs
//! [OFW-4.93 lv2_kernel a:0x80000000000aa798-0x80000000000aa7ac]:
//! - r3 = the device id at +152 of the kernel's device object;
//! - r4 to r7 = the r4 to r7 of the kernel function's own caller
//!   [OFW-4.93 lv2_kernel a:0x80000000000aa63c-0x80000000000aa648].
//!
//! On r3 = 0 it keeps r4 as the region id and r5 as the tag
//! [OFW-4.93 lv2_kernel a:0x80000000000aa7b4-0x80000000000aa7c8].

use super::status::{
    LV1_CONDITION_NOT_SATISFIED, LV1_DENIED_BY_POLICY, LV1_DUPLICATE_ENTRY,
    LV1_ILLEGAL_PARAMETER_VALUE, LV1_NO_ENTRY, LV1_RESOURCE_SHORTAGE, LV1_WRONG_STATE,
};

/// The ID in the microtest suite of the console capture of lv1's policy
/// entry 4, and of the region managers of the storage devices.
pub const CREATE_REGION_CAPTURE: &str = "lv1_storage_create_region";

/// The handler of hypercall 250 in one firmware's lv1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CreateRegionHandler {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The address of the `storage_create_region` handler.
    pub handler: u32,
}

/// Each firmware whose lv1 image shows the handler, ascending.
///
/// The address is the entry of hypercall 250 in the live 4.93 hypercall
/// table ([`super::table::LIVE_TABLE_HANDLERS`]).
pub const CREATE_REGION_HANDLERS: &[CreateRegionHandler] = &[CreateRegionHandler {
    firmware: "4.93",
    handler: 0x30_90F4,
}];

/// The handler of the firmware version `firmware`, or `None` when no lv1
/// image read shows it.
pub fn create_region_handler(firmware: &str) -> Option<&'static CreateRegionHandler> {
    CREATE_REGION_HANDLERS
        .iter()
        .find(|handler| handler.firmware == firmware)
}

/// The status of a call for a device that does not exist:
/// `LV1_NO_ENTRY` (-6) [OFW-4.93 lv1 a:0x251B64].
pub const CREATE_REGION_NO_DEVICE_STATUS: i64 = LV1_NO_ENTRY;

/// The status of a call for a device that the partition did not open:
/// `LV1_WRONG_STATE` (-11) [OFW-4.93 lv1 a:0x251AF4].
pub const CREATE_REGION_NOT_READY_STATUS: i64 = LV1_WRONG_STATE;

/// The index of the policy table's entry that the core asks
/// [OFW-4.93 lv1 a:0x251ADC].
pub const CREATE_REGION_POLICY_INDEX: u64 = 4;

/// The command that the core asks the policy for
/// [OFW-4.93 lv1 a:0x251AE4].
pub const CREATE_REGION_POLICY_COMMAND: u64 = 1;

/// The right that the deciding policy record must hold
/// [OFW-4.93 lv1 a:0x251AEC].
pub const CREATE_REGION_POLICY_RIGHT: u64 = 1;

/// The status of a call that lv1's policy refuses to the partition:
/// `LV1_DENIED_BY_POLICY` (-4) [OFW-4.93 lv1 a:0x251B20].
pub const CREATE_REGION_DENIED_STATUS: i64 = LV1_DENIED_BY_POLICY;

/// The status of a call for a device whose slot 42 answers false:
/// `LV1_CONDITION_NOT_SATISFIED` (-16) [OFW-4.93 lv1 a:0x254AA8].
pub const CREATE_REGION_NOT_CREATABLE_STATUS: i64 = LV1_CONDITION_NOT_SATISFIED;

/// The bytes at the start of a device that its region table holds. No
/// new region starts in them [OFW-4.93 lv1 a:0x25C5A4-0x25C5D8].
pub const REGION_TABLE_BYTES: u64 = 4096;

/// The status of a start sector, a sector count or an r6 that the
/// manager refuses: `LV1_ILLEGAL_PARAMETER_VALUE` (-17)
/// [OFW-4.93 lv1 a:0x25C7E0].
pub const CREATE_REGION_BAD_RANGE_STATUS: i64 = LV1_ILLEGAL_PARAMETER_VALUE;

/// The status of a call while the manager holds no free region object:
/// `LV1_RESOURCE_SHORTAGE` (-2) [OFW-4.93 lv1 a:0x25C78C].
pub const CREATE_REGION_NO_FREE_REGION_STATUS: i64 = LV1_RESOURCE_SHORTAGE;

/// The status of a new region that overlaps a region of the list:
/// `LV1_DUPLICATE_ENTRY` (-7) [OFW-4.93 lv1 a:0x25C888].
pub const CREATE_REGION_OVERLAP_STATUS: i64 = LV1_DUPLICATE_ENTRY;

/// One region of a region manager's list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ManagedRegion {
    /// The start sector, at +64 of the region object.
    pub start: u64,
    /// The sector count, at +72 of the region object.
    pub size: u64,
}

/// The answer of slot 42 of a device's virtual table, and the region
/// manager of a device that takes a new region.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegionCreation {
    /// Slot 42 answers false.
    Refused,
    /// Slot 42 answers true, and the manager holds this state.
    Manager(RegionManager),
}

/// The state of a device's region manager after boot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RegionManager {
    /// The regions of the list, in list order. The first region covers
    /// the device.
    pub regions: &'static [ManagedRegion],
    /// The number of free region objects.
    pub free: u64,
}

/// One storage device's answer of slot 42 and its region manager.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RegionDevice {
    /// The device id on the storage bus.
    pub id: u64,
    /// The answer of slot 42, and the manager.
    pub creation: RegionCreation,
}

/// The region managers of one firmware's storage devices after boot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RegionManagers {
    /// The firmware versions.
    pub firmware: &'static [&'static str],
    /// Whether lv1's policy passes the call of the game OS partition.
    pub game_os_policy_passes: bool,
    /// Each device of the bus table, ascending by id.
    pub devices: &'static [RegionDevice],
}

impl RegionManagers {
    /// The device of id `id`, or `None` when the table holds no such
    /// device.
    pub fn device(&self, id: u64) -> Option<&'static RegionDevice> {
        self.devices.iter().find(|device| device.id == id)
    }
}

/// The 4.93 regions of device 1, from `region.tsv` of
/// [`CREATE_REGION_CAPTURE`].
const DEVICE_1_REGIONS: &[ManagedRegion] = &[
    ManagedRegion {
        start: 0,
        size: 0x8000,
    },
    ManagedRegion {
        start: 0x8,
        size: 0x77F8,
    },
    ManagedRegion {
        start: 0x7900,
        size: 0x100,
    },
    ManagedRegion {
        start: 0x7A00,
        size: 0x400,
    },
];

/// The 4.93 regions of device 3. The region at sector 8 is not in the
/// game OS partition's repository nodes.
const DEVICE_3_REGIONS: &[ManagedRegion] = &[
    ManagedRegion {
        start: 0,
        size: 0x0DF9_4BB0,
    },
    ManagedRegion {
        start: 0x8,
        size: 0x8_0000,
    },
    ManagedRegion {
        start: 0x8_0020,
        size: 0x0DB1_4B90,
    },
    ManagedRegion {
        start: 0x0DB9_4BB0,
        size: 0x3F_FFF8,
    },
];

/// The 4.93 regions of device 4.
const DEVICE_4_REGIONS: &[ManagedRegion] = &[
    ManagedRegion {
        start: 0,
        size: 0x8_0000,
    },
    ManagedRegion {
        start: 0x8,
        size: 0x75F8,
    },
    ManagedRegion {
        start: 0x7800,
        size: 0x6_3E00,
    },
    ManagedRegion {
        start: 0x6_B600,
        size: 0x8000,
    },
    ManagedRegion {
        start: 0x7_3600,
        size: 0x400,
    },
    ManagedRegion {
        start: 0x7_3A00,
        size: 0x2000,
    },
    ManagedRegion {
        start: 0x7_7C00,
        size: 0x200,
    },
];

/// The region managers whose state a source gives.
///
/// At 4.93 the files of [`CREATE_REGION_CAPTURE`] give each value. Slot
/// 42 is the method 0x2747F4 for device 0 and 0x2718AC for device 2,
/// which return 0 [OFW-4.93 lv1 a:0x35E668-0x35E66C]
/// [OFW-4.93 lv1 a:0x2747F4] [OFW-4.93 lv1 a:0x35E4C0-0x35E4C4]
/// [OFW-4.93 lv1 a:0x2718AC]. It is 0x2532D0 for devices 1 and 4, which
/// returns 1 [OFW-4.93 lv1 a:0x35E838-0x35E83C]
/// [OFW-4.93 lv1 a:0x35E148-0x35E14C] [OFW-4.93 lv1 a:0x2532D0]. For
/// device 3 it is 0x26D9E8, which returns 1 while the byte at +7904 is 0
/// [OFW-4.93 lv1 a:0x35E318-0x35E31C] [OFW-4.93 lv1 a:0x26D9E8-0x26D9EC].
pub const REGION_MANAGERS: &[RegionManagers] = &[RegionManagers {
    firmware: &["4.93"],
    game_os_policy_passes: true,
    devices: &[
        RegionDevice {
            id: 0,
            creation: RegionCreation::Refused,
        },
        RegionDevice {
            id: 1,
            creation: RegionCreation::Manager(RegionManager {
                regions: DEVICE_1_REGIONS,
                free: 4,
            }),
        },
        RegionDevice {
            id: 2,
            creation: RegionCreation::Refused,
        },
        RegionDevice {
            id: 3,
            creation: RegionCreation::Manager(RegionManager {
                regions: DEVICE_3_REGIONS,
                free: 4,
            }),
        },
        RegionDevice {
            id: 4,
            creation: RegionCreation::Manager(RegionManager {
                regions: DEVICE_4_REGIONS,
                free: 1,
            }),
        },
    ],
}];

/// The region managers at the firmware version `firmware`, or `None`
/// when no source gives them.
pub fn region_managers(firmware: &str) -> Option<&'static RegionManagers> {
    REGION_MANAGERS
        .iter()
        .find(|managers| managers.firmware.contains(&firmware))
}

/// Whether lv1's overlap test finds that `new` overlaps `old`.
///
/// The test is true unless `new` ends before `old` starts, or `new`
/// starts at or past the end of `old`. Each end is a 64-bit sum that
/// wraps [OFW-4.93 lv1 a:0x25D434-0x25D474].
pub const fn regions_overlap(new: ManagedRegion, old: ManagedRegion) -> bool {
    new.start.wrapping_add(new.size) >= old.start && new.start < old.start.wrapping_add(old.size)
}

/// The outcome of the manager's create function's checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CreateCheck {
    /// lv1 returns this status.
    Refused(i64),
    /// The call passes each check, and lv1 continues to write the region
    /// table.
    Passed,
    /// lv1's function reads a value that no source gives: the device's
    /// block size is 0, or the manager's list is empty.
    Unread,
}

/// The outcome of the manager's create function's checks for the region
/// of `size` sectors at the sector `start`, with the call's `r6`, on a
/// device of `block_size`-byte blocks.
pub fn create_check(
    manager: &RegionManager,
    block_size: u64,
    start: u64,
    size: u64,
    r6: u64,
) -> CreateCheck {
    let (Some(&whole), Some(table_sectors)) = (
        manager.regions.first(),
        REGION_TABLE_BYTES.checked_div(block_size),
    ) else {
        return CreateCheck::Unread;
    };
    let in_range = table_sectors <= start && start < whole.size && whole.size - start >= size;
    if !in_range || r6 != 0 {
        return CreateCheck::Refused(CREATE_REGION_BAD_RANGE_STATUS);
    }
    if manager.free == 0 {
        return CreateCheck::Refused(CREATE_REGION_NO_FREE_REGION_STATUS);
    }
    let new = ManagedRegion { start, size };
    let overlaps = manager
        .regions
        .iter()
        .skip(1)
        .any(|&old| regions_overlap(new, old));
    if overlaps {
        return CreateCheck::Refused(CREATE_REGION_OVERLAP_STATUS);
    }
    CreateCheck::Passed
}

#[cfg(test)]
#[path = "tests/storage_region_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/storage_region_console_tests.rs"]
pub(crate) mod console_tests;
