//! Hypercall 251, `storage_delete_region`: lv1 checks a deletion of a
//! region of a storage device, unlinks the region, and writes the
//! device's region table.
//!
//! The model answers each check that comes before the deletion. No read
//! covers the write of the region table, so a call that passes each
//! check is a refusal, and the model deletes no region.
//!
//! Facts: `docs/reference/facts/lv1/storage.md`, sections
//! `storage_delete_region` and `The region manager's delete function`.

use cellgov_ps3_abi::lv1::call::STORAGE_DELETE_REGION;
use cellgov_ps3_abi::lv1::storage::{STORAGE_DEVICE_ID_MAX, STORAGE_NOTIFICATION_DEVICE_ID};
use cellgov_ps3_abi::lv1::storage_region::{
    region_managers, RegionCreation, CREATE_REGION_DENIED_STATUS, CREATE_REGION_NOT_READY_STATUS,
    CREATE_REGION_NO_DEVICE_STATUS,
};
use cellgov_ps3_abi::lv1::storage_region_acl::region_access_lists;
use cellgov_ps3_abi::lv1::storage_region_delete::{
    delete_region, delete_region_handler, protection_word, DeleteRegion,
    DELETE_REGION_NOT_ACCESSIBLE_STATUS,
};
use cellgov_ps3_abi::lv1::storage_registration::registration;

use super::write::lv1_answer;
use crate::answer::{HypercallDisposition, UnmodelledError};
use crate::group::device_bus::DeviceBusState;
use crate::group::hypercall::Hypercall;
use crate::request::HypercallRequest;

/// The hypercalls this module answers.
pub(crate) const HYPERCALLS: &[Hypercall] = &[Hypercall {
    number: STORAGE_DELETE_REGION,
    name: "storage_delete_region",
    cost: None,
    handler: |request, input| {
        storage_delete_region(request, input.firmware, input.groups.device_bus())
    },
}];

/// The call at a firmware whose lv1 handler no image read shows.
const UNREAD_FIRMWARE: UnmodelledError =
    UnmodelledError::new("a storage_delete_region at a firmware whose lv1 handler is not read");

/// The call at a firmware whose storage bus table, region managers,
/// access entries or protection word no source gives, and the call
/// whose protection check reads the rights of an unused entry 0.
const UNSOURCED_STATE: UnmodelledError = UnmodelledError::new(
    "a storage_delete_region at a firmware whose regions or protection word no source gives",
);

/// The call for device -1, from a partition that opened the storage
/// bus.
///
/// No read covers slot 42 of the storage bus object, and its region
/// list is empty.
const NOTIFICATION_DEVICE: UnmodelledError = UnmodelledError::new(
    "a storage_delete_region for the notification device, whose region manager holds no region",
);

/// The call that passes each check.
///
/// lv1 unlinks the region, then writes the device's region table with
/// the write of `storage_create_region` [OFW-4.93 lv1 a:0x25CBA0-0x25CBB4].
/// No read covers that write.
const TABLE_WRITE: UnmodelledError = UnmodelledError::new(
    "a storage_delete_region that passes each check, whose region table write is not read",
);

/// Hypercall 251: the deletion of the region r4 of the storage device
/// r3.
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
///    [`DELETE_REGION_NOT_ACCESSIBLE_STATUS`];
/// 5. a region that the manager refuses gets the manager's status; see
///    [`delete_region`].
///
/// The model makes these assumptions:
/// - The caller is the game OS partition.
/// - No call of another partition changed a region, an access entry or
///   the protection word after boot.
///
/// The call is a refusal in these cases:
/// - no lv1 image read shows the handler for `firmware`;
/// - no source gives the bus table, the region managers, the access
///   entries or the protection word for `firmware`;
/// - r3 is -1, and the partition opened the storage bus;
/// - the protection check reads the rights of an unused entry 0;
/// - the call passes each check.
pub(crate) fn storage_delete_region(
    request: &HypercallRequest,
    firmware: Option<&str>,
    devices: &DeviceBusState,
) -> HypercallDisposition {
    if firmware.and_then(delete_region_handler).is_none() {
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
    let (Some(table), Some(managers), Some(lists), Some(protection)) = (
        firmware.and_then(registration),
        firmware.and_then(region_managers),
        firmware.and_then(region_access_lists),
        firmware.and_then(protection_word),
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
        return lv1_answer(DELETE_REGION_NOT_ACCESSIBLE_STATUS);
    }
    let Some(access) = lists.device(device) else {
        return UNSOURCED_STATE.refusal(request);
    };
    match delete_region(access, protection, request.r(4)) {
        DeleteRegion::Refused(status) => lv1_answer(status),
        DeleteRegion::Unread => UNSOURCED_STATE.refusal(request),
        DeleteRegion::Deleted => TABLE_WRITE.refusal(request),
    }
}

#[cfg(test)]
#[path = "tests/region_delete_tests.rs"]
mod tests;
