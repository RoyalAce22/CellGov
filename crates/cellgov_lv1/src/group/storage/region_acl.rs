//! Hypercall 253, `storage_get_region_acl`: lv1 gives one access entry
//! of a region of a storage device.
//!
//! The facts are in [`cellgov_ps3_abi::lv1::storage_region_acl`]. The
//! model answers from the regions and access entries that lv1 holds
//! after boot. The call changes no state.

use cellgov_ps3_abi::lv1::call::STORAGE_GET_REGION_ACL;
use cellgov_ps3_abi::lv1::status::{zero_extended, LV1_SUCCESS};
use cellgov_ps3_abi::lv1::storage::{STORAGE_DEVICE_ID_MAX, STORAGE_NOTIFICATION_DEVICE_ID};
use cellgov_ps3_abi::lv1::storage_region::{
    region_managers, RegionCreation, CREATE_REGION_DENIED_STATUS, CREATE_REGION_NOT_READY_STATUS,
    CREATE_REGION_NO_DEVICE_STATUS,
};
use cellgov_ps3_abi::lv1::storage_region_acl::{
    region_access_lists, region_acl, region_acl_handler, RegionAcl,
    REGION_ACL_NOT_ACCESSIBLE_STATUS,
};
use cellgov_ps3_abi::lv1::storage_registration::registration;

use super::write::lv1_answer;
use crate::answer::{HypercallAnswer, HypercallDisposition, UnmodelledError};
use crate::group::device_bus::DeviceBusState;
use crate::group::hypercall::Hypercall;
use crate::request::HypercallRequest;

/// The hypercalls this module answers.
pub(crate) const HYPERCALLS: &[Hypercall] = &[Hypercall {
    number: STORAGE_GET_REGION_ACL,
    name: "storage_get_region_acl",
    cost: None,
    handler: |request, input| {
        storage_get_region_acl(request, input.firmware, input.groups.device_bus())
    },
}];

/// The call at a firmware whose lv1 handler no image read shows.
const UNREAD_FIRMWARE: UnmodelledError =
    UnmodelledError::new("a storage_get_region_acl at a firmware whose lv1 handler is not read");

/// The call at a firmware whose storage bus table, region managers or
/// access entries no source gives.
const UNSOURCED_STATE: UnmodelledError = UnmodelledError::new(
    "a storage_get_region_acl at a firmware whose region access entries no source gives",
);

/// The call for device -1, from a partition that opened the storage
/// bus.
///
/// No read covers slot 42 of the storage bus object. Its region list is
/// empty, so lv1's manager function loads a link from lv1 address 8 or
/// 24 [OFW-4.93 lv1 a:0x25B564-0x25B5A0].
const NOTIFICATION_DEVICE: UnmodelledError = UnmodelledError::new(
    "a storage_get_region_acl for the notification device, whose region manager holds no region",
);

/// The call for a region of a device whose region list is empty.
///
/// lv1's manager function then loads a link from its own address 8 or
/// 24, and no source gives that memory; see [`region_acl`]. No device
/// of [`region_access_lists`] has an empty list, so no call reaches
/// this refusal today.
const EMPTY_REGION_LIST: UnmodelledError =
    UnmodelledError::new("a storage_get_region_acl for a device whose region list is empty");

/// Hypercall 253: the access entry r5 of the region r4 of the storage
/// device r3.
///
/// A call that passes each check gets 0 in r3, the entry's `ss.laid`
/// value in r4 and its rights in r5. A call that fails one of lv1's
/// checks gets lv1's own r3, zero-extended, with r4 to r10 cleared, in
/// lv1's order:
/// 1. a device id above 6 other than -1, or a device that the bus table
///    does not hold, gets [`CREATE_REGION_NO_DEVICE_STATUS`];
/// 2. a device that the partition did not open gets
///    [`CREATE_REGION_NOT_READY_STATUS`];
/// 3. a call that lv1's policy refuses gets
///    [`CREATE_REGION_DENIED_STATUS`];
/// 4. a device whose slot 42 answers false gets
///    [`REGION_ACL_NOT_ACCESSIBLE_STATUS`];
/// 5. a region or an entry that the manager refuses gets the manager's
///    status; see [`region_acl`].
///
/// The model makes these assumptions:
/// - The caller is the game OS partition.
/// - No call of another partition changed a region or an access entry
///   after boot.
///
/// The call is a refusal in these cases:
/// - no lv1 image read shows the handler for `firmware`;
/// - no source gives the bus table, the region managers or the access
///   entries for `firmware`;
/// - r3 is -1, and the partition opened the storage bus;
/// - the device's region list is empty.
pub(crate) fn storage_get_region_acl(
    request: &HypercallRequest,
    firmware: Option<&str>,
    devices: &DeviceBusState,
) -> HypercallDisposition {
    if firmware.and_then(region_acl_handler).is_none() {
        return UNREAD_FIRMWARE.refusal(request);
    }
    let device = request.r(3);
    if device == STORAGE_NOTIFICATION_DEVICE_ID {
        if devices.storage_bus_open().is_none() {
            return lv1_answer(CREATE_REGION_NOT_READY_STATUS);
        }
        return NOTIFICATION_DEVICE.refusal(request);
    }
    if device > STORAGE_DEVICE_ID_MAX {
        return lv1_answer(CREATE_REGION_NO_DEVICE_STATUS);
    }
    let (Some(table), Some(managers), Some(lists)) = (
        firmware.and_then(registration),
        firmware.and_then(region_managers),
        firmware.and_then(region_access_lists),
    ) else {
        return UNSOURCED_STATE.refusal(request);
    };
    if table.device(device).is_none() {
        return lv1_answer(CREATE_REGION_NO_DEVICE_STATUS);
    }
    let Some(modelled) = managers.device(device) else {
        return UNSOURCED_STATE.refusal(request);
    };
    if devices.storage_device_open(device).is_none() {
        return lv1_answer(CREATE_REGION_NOT_READY_STATUS);
    }
    if !managers.game_os_policy_passes {
        return lv1_answer(CREATE_REGION_DENIED_STATUS);
    }
    if modelled.creation == RegionCreation::Refused {
        return lv1_answer(REGION_ACL_NOT_ACCESSIBLE_STATUS);
    }
    let Some(access) = lists.device(device) else {
        return UNSOURCED_STATE.refusal(request);
    };
    match region_acl(access, request.r(4), request.r(5)) {
        RegionAcl::Refused(status) => lv1_answer(status),
        RegionAcl::Unsourced => EMPTY_REGION_LIST.refusal(request),
        RegionAcl::Entry(entry) => HypercallDisposition::Answered(HypercallAnswer::lv1_status(
            zero_extended(LV1_SUCCESS),
            [entry.laid, entry.rights],
        )),
    }
}

#[cfg(test)]
#[path = "tests/region_acl_tests.rs"]
mod tests;
