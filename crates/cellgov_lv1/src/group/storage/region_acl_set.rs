//! Hypercall 252, `storage_set_region_acl`: lv1 checks a change of an
//! access entry of a region of a storage device, changes the entry, and
//! writes the device's region table.
//!
//! The model answers each check that comes before the change. No read
//! covers the write of the region table, so a call that passes each
//! check is a refusal, and the model changes no entry.
//!
//! Facts: `docs/reference/facts/lv1/storage.md`, sections
//! `storage_set_region_acl` and `The region manager's set function`.

use cellgov_ps3_abi::lv1::call::STORAGE_SET_REGION_ACL;
use cellgov_ps3_abi::lv1::storage::{STORAGE_DEVICE_ID_MAX, STORAGE_NOTIFICATION_DEVICE_ID};
use cellgov_ps3_abi::lv1::storage_region::{
    region_managers, RegionCreation, CREATE_REGION_DENIED_STATUS, CREATE_REGION_NOT_READY_STATUS,
    CREATE_REGION_NO_DEVICE_STATUS,
};
use cellgov_ps3_abi::lv1::storage_region_acl::region_access_lists;
use cellgov_ps3_abi::lv1::storage_region_acl_set::{
    set_region_acl, set_region_acl_handler, SetRegionAcl, SET_REGION_ACL_NOT_ACCESSIBLE_STATUS,
};
use cellgov_ps3_abi::lv1::storage_registration::registration;

use super::write::lv1_answer;
use crate::answer::{HypercallDisposition, UnmodelledError};
use crate::group::device_bus::DeviceBusState;
use crate::group::hypercall::Hypercall;
use crate::request::HypercallRequest;

/// The hypercalls this module answers.
pub(crate) const HYPERCALLS: &[Hypercall] = &[Hypercall {
    number: STORAGE_SET_REGION_ACL,
    name: "storage_set_region_acl",
    cost: None,
    handler: |request, input| {
        storage_set_region_acl(request, input.firmware, input.groups.device_bus())
    },
}];

/// The call at a firmware whose lv1 handler no image read shows.
const UNREAD_FIRMWARE: UnmodelledError =
    UnmodelledError::new("a storage_set_region_acl at a firmware whose lv1 handler is not read");

/// The call at a firmware whose storage bus table, region managers or
/// access entries no source gives.
const UNSOURCED_STATE: UnmodelledError = UnmodelledError::new(
    "a storage_set_region_acl at a firmware whose region access entries no source gives",
);

/// The call for device -1, from a partition that opened the storage
/// bus.
///
/// No read covers slot 42 of the storage bus object, and its region
/// list is empty.
const NOTIFICATION_DEVICE: UnmodelledError = UnmodelledError::new(
    "a storage_set_region_acl for the notification device, whose region manager holds no region",
);

/// The call that passes each check.
///
/// lv1 changes the entry, then writes the device's region table with
/// the write of `storage_create_region` [OFW-4.93 lv1 a:0x25B490-0x25B4C0]
/// [OFW-4.93 lv1 a:0x25B500-0x25B514]. No read covers that write.
const TABLE_WRITE: UnmodelledError = UnmodelledError::new(
    "a storage_set_region_acl that passes each check, whose region table write is not read",
);

/// Hypercall 252: the access entry for the `ss.laid` value r5 with the
/// rights r6 on the region r4 of the storage device r3.
///
/// A call that fails one of lv1's checks gets lv1's own r3,
/// zero-extended, with r4 to r10 cleared, in lv1's order:
/// 1. a device id above 6 other than -1, or a device that the bus table
///    does not hold, gets [`CREATE_REGION_NO_DEVICE_STATUS`];
/// 2. a device that the partition did not open gets
///    [`CREATE_REGION_NOT_READY_STATUS`];
/// 3. a call that lv1's policy refuses gets
///    [`CREATE_REGION_DENIED_STATUS`];
/// 4. a device whose slot 42 answers false gets
///    [`SET_REGION_ACL_NOT_ACCESSIBLE_STATUS`];
/// 5. a region or an entry that the manager refuses gets the manager's
///    status; see [`set_region_acl`].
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
/// - the call passes each check.
pub(crate) fn storage_set_region_acl(
    request: &HypercallRequest,
    firmware: Option<&str>,
    devices: &DeviceBusState,
) -> HypercallDisposition {
    if firmware.and_then(set_region_acl_handler).is_none() {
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
        return lv1_answer(SET_REGION_ACL_NOT_ACCESSIBLE_STATUS);
    }
    let Some(access) = lists.device(device) else {
        return UNSOURCED_STATE.refusal(request);
    };
    match set_region_acl(access, request.r(4), request.r(5), request.r(6)) {
        SetRegionAcl::Refused(status) => lv1_answer(status),
        SetRegionAcl::Changed => TABLE_WRITE.refusal(request),
    }
}

#[cfg(test)]
#[path = "tests/region_acl_set_tests.rs"]
mod tests;
