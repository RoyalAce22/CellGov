//! lv1's `storage_set_region_acl` (hypercall 252): the checks that it
//! makes before it changes an access entry of a region and writes the
//! device's region table, and the statuses of the calls that it refuses.
//!
//! The call never changes region 0. After a change of an entry, lv1
//! writes the device's region table, and r4 returns the write's tag.
//!
//! Facts: `docs/reference/facts/lv1/storage.md`, sections
//! `storage_set_region_acl` and `The region manager's set function`.

use core::ops::RangeInclusive;

use super::status::{
    LV1_CONDITION_NOT_SATISFIED, LV1_ILLEGAL_PARAMETER_VALUE, LV1_NO_ENTRY, LV1_RESOURCE_SHORTAGE,
};
use super::storage_region_acl::DeviceAccess;

/// The handler of hypercall 252 in one firmware's lv1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SetRegionAclHandler {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The address of the `storage_set_region_acl` handler.
    pub handler: u32,
}

/// Each firmware whose lv1 image shows the handler, ascending.
///
/// The address is the entry of hypercall 252 in the live 4.93 hypercall
/// table ([`super::table::LIVE_TABLE_HANDLERS`]).
pub const SET_REGION_ACL_HANDLERS: &[SetRegionAclHandler] = &[SetRegionAclHandler {
    firmware: "4.93",
    handler: 0x30_8D08,
}];

/// The handler of the firmware version `firmware`, or `None` when no lv1
/// image read shows it.
pub fn set_region_acl_handler(firmware: &str) -> Option<&'static SetRegionAclHandler> {
    SET_REGION_ACL_HANDLERS
        .iter()
        .find(|handler| handler.firmware == firmware)
}

/// The index of the policy table's entry that the core asks
/// [OFW-4.93 lv1 a:0x251834].
pub const SET_REGION_ACL_POLICY_INDEX: u64 = 4;

/// The command that the core asks the policy for
/// [OFW-4.93 lv1 a:0x25183C].
pub const SET_REGION_ACL_POLICY_COMMAND: u64 = 1;

/// The right that the deciding policy record must hold
/// [OFW-4.93 lv1 a:0x251844].
pub const SET_REGION_ACL_POLICY_RIGHT: u64 = 1;

/// The status of a call for a device whose slot 42 answers false:
/// `LV1_CONDITION_NOT_SATISFIED` (-16) [OFW-4.93 lv1 a:0x25414C].
pub const SET_REGION_ACL_NOT_ACCESSIBLE_STATUS: i64 = LV1_CONDITION_NOT_SATISFIED;

/// The region ids that the set function takes
/// [OFW-4.93 lv1 a:0x25B3F0-0x25B3F8].
pub const SET_REGION_IDS: RangeInclusive<u64> = 1..=7;

/// The status of a region id outside [`SET_REGION_IDS`]:
/// `LV1_ILLEGAL_PARAMETER_VALUE` (-17) [OFW-4.93 lv1 a:0x25B418].
pub const SET_REGION_ACL_BAD_REGION_STATUS: i64 = LV1_ILLEGAL_PARAMETER_VALUE;

/// The status of a region id past the end of the list:
/// `LV1_NO_ENTRY` (-6) [OFW-4.93 lv1 a:0x25B44C].
pub const SET_REGION_ACL_NO_REGION_STATUS: i64 = LV1_NO_ENTRY;

/// The status of a removal for an `ss.laid` value that no used entry
/// names: `LV1_NO_ENTRY` (-6) [OFW-4.93 lv1 a:0x25D574].
pub const SET_REGION_ACL_NO_ENTRY_STATUS: i64 = LV1_NO_ENTRY;

/// The status of a new `ss.laid` value for a region with no unused
/// entry: `LV1_RESOURCE_SHORTAGE` (-2) [OFW-4.93 lv1 a:0x25D528].
pub const SET_REGION_ACL_NO_FREE_ENTRY_STATUS: i64 = LV1_RESOURCE_SHORTAGE;

/// The answer of the set function's checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetRegionAcl {
    /// lv1 returns this status, and changes no entry.
    Refused(i64),
    /// lv1 changes the entry, then writes the device's region table.
    Changed,
}

/// The answer of the set function's checks for the `ss.laid` value
/// `laid` and the rights `rights` on the region `region` of `device`.
pub fn set_region_acl(device: &DeviceAccess, region: u64, laid: u64, rights: u64) -> SetRegionAcl {
    if !SET_REGION_IDS.contains(&region) {
        return SetRegionAcl::Refused(SET_REGION_ACL_BAD_REGION_STATUS);
    }
    let Some(list) = usize::try_from(region)
        .ok()
        .and_then(|region| device.regions.get(region))
    else {
        return SetRegionAcl::Refused(SET_REGION_ACL_NO_REGION_STATUS);
    };
    let named = list.iter().flatten().any(|entry| entry.laid == laid);
    if named || (rights != 0 && list.iter().any(Option::is_none)) {
        return SetRegionAcl::Changed;
    }
    if rights == 0 {
        SetRegionAcl::Refused(SET_REGION_ACL_NO_ENTRY_STATUS)
    } else {
        SetRegionAcl::Refused(SET_REGION_ACL_NO_FREE_ENTRY_STATUS)
    }
}

#[cfg(test)]
#[path = "tests/storage_region_acl_set_tests.rs"]
mod tests;
