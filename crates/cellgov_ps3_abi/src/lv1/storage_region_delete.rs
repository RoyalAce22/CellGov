//! lv1's `storage_delete_region` (hypercall 251): the checks that it
//! makes before it deletes a region and writes the device's region
//! table, and the statuses of the calls that it refuses.
//!
//! The facts come from the 4.93 `lv1.self`, decrypted offline and read
//! with `cellgov dev disasm`. The regions and their access entries come
//! from the console capture
//! [`super::storage_region_acl::REGION_ACL_CAPTURE`], and the
//! protection word comes from [`DELETE_REGION_CAPTURE`]. The repository
//! holds no byte of lv1, only these facts. The path of a call:
//! 1. The handler, at [OFW-4.93 lv1 a:0x308FB4] in the live table,
//!    zeroes the return slot of r4, HSPRG0 - 0x6A38. It calls the core
//!    with the caller's partition, r3, r4 and the slot's address
//!    [OFW-4.93 lv1 a:0x309040-0x30906C]. It returns the core's r3
//!    zero-extended [OFW-4.93 lv1 a:0x3090D4].
//! 2. The core [OFW-4.93 lv1 a:0x251918] makes the device, ready and
//!    policy checks of `storage_create_region`'s core, in the same order
//!    and with the same statuses [OFW-4.93 lv1 a:0x25191C-0x2519C4]
//!    [OFW-4.93 lv1 a:0x2519EC-0x2519F0]. The policy query is the same:
//!    entry 4, command 1, right 1 [OFW-4.93 lv1 a:0x251988-0x251998].
//! 3. The method [OFW-4.93 lv1 a:0x254920] asks slot 42 of the device's
//!    virtual table, the method that `storage_create_region` asks. A
//!    false answer gives [`DELETE_REGION_NOT_ACCESSIBLE_STATUS`]
//!    [OFW-4.93 lv1 a:0x254958-0x254978].
//! 4. The method takes the lock at +136 of the device and stores 5 at
//!    +3456. It calls the delete function of the region manager at +144
//!    [OFW-4.93 lv1 a:0x25497C-0x2549C0]. On a failure it stores the old
//!    word at +3456 again [OFW-4.93 lv1 a:0x2549D0]. On success it keeps
//!    the partition at +3504 and the tag at +3512
//!    [OFW-4.93 lv1 a:0x254A10-0x254A18].
//!
//! # The region manager's delete function
//!
//! The function [OFW-4.93 lv1 a:0x25CA88] makes these checks. The first
//! failure is the answer:
//! 1. A region id above [`DELETE_REGION_ID_MAX`] gives
//!    [`DELETE_REGION_BAD_REGION_STATUS`]
//!    [OFW-4.93 lv1 a:0x25CA8C-0x25CAB8].
//! 2. Region 0 makes no other check. The function unlinks each region
//!    after the first, or after the second when the manager's word at
//!    +16 is not 0 [OFW-4.93 lv1 a:0x25CEE4-0x25CF34]. No read covers
//!    that word.
//! 3. For another region id, the function walks its region list that
//!    number of links from the head. A list that ends first, or a link
//!    with no region object, gives [`DELETE_REGION_NO_REGION_STATUS`]
//!    [OFW-4.93 lv1 a:0x25CAD4-0x25CAF4] [OFW-4.93 lv1 a:0x25CCCC-0x25CCD0].
//! 4. The protection word is at +3976 of the storage bus object. The
//!    device's bus object is at +128 of the device, and the device is at
//!    +8 of the manager [OFW-4.93 lv1 a:0x25CAF8-0x25CB08]. When the
//!    word is [`PROTECTION_ON`], a region whose entry 0 holds rights
//!    other than -1 with [`PROTECTED_RIGHT`] set gives
//!    [`DELETE_REGION_PROTECTED_STATUS`]
//!    [OFW-4.93 lv1 a:0x25CD00-0x25CD1C]. The rights of entry 0 are at
//!    +96 of the region object.
//!
//! After the checks, the function unlinks the region
//! [OFW-4.93 lv1 a:0x25CB0C-0x25CB98]. It then writes the device's
//! region table, the write of `storage_create_region`
//! [OFW-4.93 lv1 a:0x25CBA0-0x25CBB4]. The write puts its request's tag
//! in the return slot of r4. When the write succeeds, the function gives
//! each unlinked region object back to the free list
//! [OFW-4.93 lv1 a:0x25CC30-0x25CC74]. When it fails, the function links
//! each region into the list again [OFW-4.93 lv1 a:0x25CD20-0x25CD24].
//!
//! The 4.93 kernel's call [OFW-4.93 lv2_kernel a:0x80000000000aafe0]
//! passes these inputs
//! [OFW-4.93 lv2_kernel a:0x80000000000aafd4-0x80000000000aafdc]:
//! - r3 = the device id at +152 of the kernel's device object;
//! - r4 = the r4 of the kernel function's own caller
//!   [OFW-4.93 lv2_kernel a:0x80000000000aae94].
//!
//! On r3 = 0 it keeps r4 as the tag
//! [OFW-4.93 lv2_kernel a:0x80000000000aafe4-0x80000000000aaff0].

use super::status::{LV1_CONDITION_NOT_SATISFIED, LV1_ILLEGAL_PARAMETER_VALUE, LV1_NO_ENTRY};
use super::storage_region_acl::DeviceAccess;

/// The ID in the microtest suite of the console capture of the storage
/// bus object's protection word.
pub const DELETE_REGION_CAPTURE: &str = "lv1_storage_delete_region";

/// The handler of hypercall 251 in one firmware's lv1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeleteRegionHandler {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The address of the `storage_delete_region` handler.
    pub handler: u32,
}

/// Each firmware whose lv1 image shows the handler, ascending.
///
/// The address is the entry of hypercall 251 in the live 4.93 hypercall
/// table ([`super::table::LIVE_TABLE_HANDLERS`]).
pub const DELETE_REGION_HANDLERS: &[DeleteRegionHandler] = &[DeleteRegionHandler {
    firmware: "4.93",
    handler: 0x30_8FB4,
}];

/// The handler of the firmware version `firmware`, or `None` when no lv1
/// image read shows it.
pub fn delete_region_handler(firmware: &str) -> Option<&'static DeleteRegionHandler> {
    DELETE_REGION_HANDLERS
        .iter()
        .find(|handler| handler.firmware == firmware)
}

/// The index of the policy table's entry that the core asks
/// [OFW-4.93 lv1 a:0x251988].
pub const DELETE_REGION_POLICY_INDEX: u64 = 4;

/// The command that the core asks the policy for
/// [OFW-4.93 lv1 a:0x251990].
pub const DELETE_REGION_POLICY_COMMAND: u64 = 1;

/// The right that the deciding policy record must hold
/// [OFW-4.93 lv1 a:0x251998].
pub const DELETE_REGION_POLICY_RIGHT: u64 = 1;

/// The status of a call for a device whose slot 42 answers false:
/// `LV1_CONDITION_NOT_SATISFIED` (-16) [OFW-4.93 lv1 a:0x25496C].
pub const DELETE_REGION_NOT_ACCESSIBLE_STATUS: i64 = LV1_CONDITION_NOT_SATISFIED;

/// The highest region id that the delete function takes
/// [OFW-4.93 lv1 a:0x25CA8C].
pub const DELETE_REGION_ID_MAX: u64 = 7;

/// The status of a region id above [`DELETE_REGION_ID_MAX`]:
/// `LV1_ILLEGAL_PARAMETER_VALUE` (-17) [OFW-4.93 lv1 a:0x25CAA8].
pub const DELETE_REGION_BAD_REGION_STATUS: i64 = LV1_ILLEGAL_PARAMETER_VALUE;

/// The status of a region id past the end of the list:
/// `LV1_NO_ENTRY` (-6) [OFW-4.93 lv1 a:0x25CCD0].
pub const DELETE_REGION_NO_REGION_STATUS: i64 = LV1_NO_ENTRY;

/// The value of the protection word that turns on the protection check
/// [OFW-4.93 lv1 a:0x25CB04].
pub const PROTECTION_ON: u64 = 1;

/// The right in entry 0 that protects a region from deletion
/// [OFW-4.93 lv1 a:0x25CD0C].
pub const PROTECTED_RIGHT: u64 = 0x8;

/// The status of a protected region:
/// `LV1_CONDITION_NOT_SATISFIED` (-16) [OFW-4.93 lv1 a:0x25CD10].
pub const DELETE_REGION_PROTECTED_STATUS: i64 = LV1_CONDITION_NOT_SATISFIED;

/// The protection word of one firmware's storage bus object after boot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProtectionWord {
    /// The firmware versions.
    pub firmware: &'static [&'static str],
    /// The word at +3976 of the storage bus object.
    pub word: u64,
}

/// The protection words that a source gives.
///
/// At 4.93 the file `bus.tsv` of [`DELETE_REGION_CAPTURE`] gives the
/// word.
pub const PROTECTION_WORDS: &[ProtectionWord] = &[ProtectionWord {
    firmware: &["4.93"],
    word: PROTECTION_ON,
}];

/// The protection word at the firmware version `firmware`, or `None`
/// when no source gives it.
pub fn protection_word(firmware: &str) -> Option<u64> {
    PROTECTION_WORDS
        .iter()
        .find(|word| word.firmware.contains(&firmware))
        .map(|word| word.word)
}

/// The answer of the delete function's checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeleteRegion {
    /// lv1 returns this status, and deletes no region.
    Refused(i64),
    /// lv1 unlinks the regions, then writes the device's region table.
    Deleted,
    /// The protection check reads the rights of an unused entry 0, and
    /// no source gives them.
    Unread,
}

/// The answer of the delete function's checks for the region `region`
/// of `device`, with the protection word `protection`.
pub fn delete_region(device: &DeviceAccess, protection: u64, region: u64) -> DeleteRegion {
    if region > DELETE_REGION_ID_MAX {
        return DeleteRegion::Refused(DELETE_REGION_BAD_REGION_STATUS);
    }
    if region == 0 {
        return DeleteRegion::Deleted;
    }
    let Some(list) = usize::try_from(region)
        .ok()
        .and_then(|region| device.regions.get(region))
    else {
        return DeleteRegion::Refused(DELETE_REGION_NO_REGION_STATUS);
    };
    if protection != PROTECTION_ON {
        return DeleteRegion::Deleted;
    }
    let Some(first) = list[0] else {
        return DeleteRegion::Unread;
    };
    if first.rights != u64::MAX && first.rights & PROTECTED_RIGHT != 0 {
        return DeleteRegion::Refused(DELETE_REGION_PROTECTED_STATUS);
    }
    DeleteRegion::Deleted
}

#[cfg(test)]
#[path = "tests/storage_region_delete_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/storage_region_delete_console_tests.rs"]
mod console_tests;
