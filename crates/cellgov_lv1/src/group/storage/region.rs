//! Hypercall 250, `storage_create_region`: lv1 checks a new region of a
//! storage device, and writes the device's region table.
//!
//! The model answers each check that comes before the write of the region
//! table. No read covers the write methods, so a call that passes each
//! check is a refusal, and the model keeps no new region.
//!
//! Facts: `docs/reference/facts/lv1/storage.md`, sections
//! `storage_create_region`, `The region manager's create function` and
//! `The region managers after boot`.

use cellgov_ps3_abi::lv1::call::STORAGE_CREATE_REGION;
use cellgov_ps3_abi::lv1::storage::{STORAGE_DEVICE_ID_MAX, STORAGE_NOTIFICATION_DEVICE_ID};
use cellgov_ps3_abi::lv1::storage_region::{
    create_check, create_region_handler, region_managers, CreateCheck, RegionCreation,
    CREATE_REGION_DENIED_STATUS, CREATE_REGION_NOT_CREATABLE_STATUS,
    CREATE_REGION_NOT_READY_STATUS, CREATE_REGION_NO_DEVICE_STATUS,
};
use cellgov_ps3_abi::lv1::storage_registration::registration;

use super::write::lv1_answer;
use crate::answer::{HypercallDisposition, UnmodelledError};
use crate::group::device_bus::DeviceBusState;
use crate::group::hypercall::Hypercall;
use crate::request::HypercallRequest;

/// The hypercalls this module answers.
pub(crate) const HYPERCALLS: &[Hypercall] = &[Hypercall {
    number: STORAGE_CREATE_REGION,
    name: "storage_create_region",
    cost: None,
    handler: |request, input| {
        storage_create_region(request, input.firmware, input.groups.device_bus())
    },
}];

/// The call at a firmware whose lv1 handler no image read shows.
const UNREAD_FIRMWARE: UnmodelledError =
    UnmodelledError::new("a storage_create_region at a firmware whose lv1 handler is not read");

/// The call at a firmware whose storage bus table or region managers no
/// source gives.
const UNSOURCED_STATE: UnmodelledError = UnmodelledError::new(
    "a storage_create_region at a firmware whose region managers no source gives",
);

/// The call for device -1, from a partition that opened the storage
/// bus.
///
/// lv1's create function divides by the bus object's block size of 0,
/// and reads a region at address 0 from the bus object's empty list.
///
/// Facts: `docs/reference/facts/lv1/storage.md`, section
/// `The region managers after boot`.
const NOTIFICATION_DEVICE: UnmodelledError = UnmodelledError::new(
    "a storage_create_region for the notification device, whose region manager holds no region",
);

/// The call that passes each check.
///
/// lv1 writes the device's region table through slot 41 of the device's
/// virtual table [OFW-4.93 lv1 a:0x25AE34-0x25AE9C]. No read covers
/// those write methods.
const TABLE_WRITE: UnmodelledError = UnmodelledError::new(
    "a storage_create_region that passes each check, whose region table write is not read",
);

/// Hypercall 250: a new region of r5 sectors at the sector r4 of the
/// storage device r3.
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
///    [`CREATE_REGION_NOT_CREATABLE_STATUS`];
/// 5. a call that the region manager refuses gets the manager's status;
///    see [`create_check`].
///
/// The model makes these assumptions:
/// - The caller is the game OS partition.
/// - No call of another partition changed a region manager after boot.
/// - The lock at +136 of the device is free.
///
/// The call is a refusal in these cases:
/// - no lv1 image read shows the handler for `firmware`;
/// - no source gives the bus table or the region managers for
///   `firmware`;
/// - r3 is -1, and the partition opened the storage bus;
/// - the call passes each check.
pub(crate) fn storage_create_region(
    request: &HypercallRequest,
    firmware: Option<&str>,
    devices: &DeviceBusState,
) -> HypercallDisposition {
    if firmware.and_then(create_region_handler).is_none() {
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
    let (Some(table), Some(managers)) = (
        firmware.and_then(registration),
        firmware.and_then(region_managers),
    ) else {
        return UNSOURCED_STATE.refusal(request);
    };
    let Some(registered) = table.device(device) else {
        return lv1_answer(CREATE_REGION_NO_DEVICE_STATUS);
    };
    let Some(modelled) = managers.device(device) else {
        return UNSOURCED_STATE.refusal(request);
    };
    if devices.storage_device_open(device).is_none() {
        return lv1_answer(CREATE_REGION_NOT_READY_STATUS);
    }
    if !managers.game_os_policy_passes {
        return lv1_answer(CREATE_REGION_DENIED_STATUS);
    }
    let RegionCreation::Manager(manager) = modelled.creation else {
        return lv1_answer(CREATE_REGION_NOT_CREATABLE_STATUS);
    };
    let check = create_check(
        &manager,
        registered.blk_size,
        request.r(4),
        request.r(5),
        request.r(6),
    );
    match check {
        CreateCheck::Refused(status) => lv1_answer(status),
        CreateCheck::Passed => TABLE_WRITE.refusal(request),
        CreateCheck::Unread => UNSOURCED_STATE.refusal(request),
    }
}

#[cfg(test)]
#[path = "tests/region_tests.rs"]
pub(super) mod tests;
