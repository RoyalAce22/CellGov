//! lv1's `storage_delete_region` (hypercall 251): the checks that it
//! makes before it deletes a region and writes the device's region
//! table, and the statuses of the calls that it refuses.
//!
//! A call for region 0 unlinks the regions after the first. When the
//! manager's word at +16 is not 0, the second region stays too. No read
//! covers that word.
//!
//! Facts: `docs/reference/facts/lv1/storage.md`, sections
//! `storage_delete_region` and `The region manager's delete function`.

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
