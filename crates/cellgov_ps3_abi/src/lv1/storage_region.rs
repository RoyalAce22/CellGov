//! lv1's `storage_create_region` (hypercall 250): the checks that it
//! makes before it writes a device's region table, and the statuses of
//! the calls that it refuses.
//!
//! No read covers the write methods of slot 41, which write the region
//! table to the device.
//!
//! Facts: `docs/reference/facts/lv1/storage.md`, sections
//! `storage_create_region`, `The region manager's create function` and
//! `The region table write`.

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
/// 42 answers false for devices 0 and 2, and true for devices 1, 3 and 4.
///
/// Facts: `docs/reference/facts/lv1/storage.md`, section
/// `The region managers after boot`.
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
