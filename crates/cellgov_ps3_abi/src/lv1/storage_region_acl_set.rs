//! lv1's `storage_set_region_acl` (hypercall 252): the checks that it
//! makes before it changes an access entry of a region and writes the
//! device's region table, and the statuses of the calls that it refuses.
//!
//! The facts come from the 4.93 `lv1.self`, decrypted offline and read
//! with `cellgov dev disasm`. The access entries come from the console
//! capture [`super::storage_region_acl::REGION_ACL_CAPTURE`]. The
//! repository holds no byte of lv1, only these facts. The path of a
//! call:
//! 1. The handler, at [OFW-4.93 lv1 a:0x308D08] in the live table, calls
//!    the core with the caller's partition, r3 to r6 and the address of
//!    the return slot of r4, HSPRG0 - 0x6A38
//!    [OFW-4.93 lv1 a:0x308DA0-0x308DCC]. It returns the core's r3
//!    zero-extended [OFW-4.93 lv1 a:0x308E38]. The vector's entry zeroes
//!    the return slots [OFW-4.93 lv1 a:0x0C08].
//! 2. The core [OFW-4.93 lv1 a:0x2517B4] makes the device, ready and
//!    policy checks of `storage_create_region`'s core, in the same order
//!    and with the same statuses [OFW-4.93 lv1 a:0x2517B8-0x2518AC]. The
//!    policy query is the same: entry 4, command 1, right 1
//!    [OFW-4.93 lv1 a:0x251834-0x251844].
//! 3. The method [OFW-4.93 lv1 a:0x2540DC] asks slot 42 of the device's
//!    virtual table, the method that `storage_create_region` asks. A
//!    false answer gives [`SET_REGION_ACL_NOT_ACCESSIBLE_STATUS`]
//!    [OFW-4.93 lv1 a:0x254118-0x254150].
//! 4. The method takes no lock. It stores 5 at +3456 of the device and
//!    calls the set function of the region manager at +144
//!    [OFW-4.93 lv1 a:0x254180-0x254190]. On a failure it stores the old
//!    word at +3456 again [OFW-4.93 lv1 a:0x2541A8]. On success it keeps
//!    the partition at +3504 and the tag at +3512
//!    [OFW-4.93 lv1 a:0x2541D8-0x2541E4].
//!
//! # The region manager's set function
//!
//! The function [OFW-4.93 lv1 a:0x25B3E0] makes these checks. The first
//! failure is the answer:
//! 1. A region id outside [`SET_REGION_IDS`] gives
//!    [`SET_REGION_ACL_BAD_REGION_STATUS`]
//!    [OFW-4.93 lv1 a:0x25B3F0-0x25B41C]. So the call never changes
//!    region 0.
//! 2. The function walks its region list that number of links from the
//!    head. A list that ends first, or a link with no region object,
//!    gives [`SET_REGION_ACL_NO_REGION_STATUS`]
//!    [OFW-4.93 lv1 a:0x25B420-0x25B478].
//! 3. Rights of 0 remove an entry. The remove function
//!    [OFW-4.93 lv1 a:0x25D548] clears the first used entry that names
//!    the `ss.laid` value. No such entry gives
//!    [`SET_REGION_ACL_NO_ENTRY_STATUS`]
//!    [OFW-4.93 lv1 a:0x25D548-0x25D598].
//! 4. Other rights set an entry. The set function
//!    [OFW-4.93 lv1 a:0x25D4BC] gives the new rights to the first used
//!    entry that names the `ss.laid` value
//!    [OFW-4.93 lv1 a:0x25D4BC-0x25D4FC]. Otherwise it marks the first
//!    unused entry used, with the value and the rights. No unused entry
//!    gives [`SET_REGION_ACL_NO_FREE_ENTRY_STATUS`]
//!    [OFW-4.93 lv1 a:0x25D500-0x25D544].
//!
//! lv1 compares all 64 bits of the region id, the `ss.laid` value and
//! the rights [OFW-4.93 lv1 a:0x25B3F8] [OFW-4.93 lv1 a:0x25B47C]
//! [OFW-4.93 lv1 a:0x25D4E0].
//!
//! After a change of an entry, the function writes the device's region
//! table, the write of `storage_create_region`
//! [OFW-4.93 lv1 a:0x25B490-0x25B4C0] [OFW-4.93 lv1 a:0x25B500-0x25B514].
//! The write puts its request's tag in the return slot of r4.
//!
//! The 4.93 kernel's call [OFW-4.93 lv2_kernel a:0x80000000000ad2a4]
//! passes these inputs
//! [OFW-4.93 lv2_kernel a:0x80000000000ad290-0x80000000000ad2a0]:
//! - r3 = the device id at +152 of the kernel's device object;
//! - r4 to r6 = the r4 to r6 of the kernel function's own caller
//!   [OFW-4.93 lv2_kernel a:0x80000000000ad144-0x80000000000ad14c].
//!
//! On r3 = 0 it keeps r4 as the tag
//! [OFW-4.93 lv2_kernel a:0x80000000000ad2a8-0x80000000000ad2b4].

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
