//! Hypercall 249, `storage_get_async_status`: lv1 gives the partition a
//! completed request of the notification device, the drive, the disk or the
//! flash device, and frees its tag.
//!
//! Facts: `hcall:storage_get_async_status`, `topic:lv1.storage.status_method_of_the_storage_bus`.

use cellgov_ps3_abi::lv1::call::STORAGE_GET_ASYNC_STATUS;
use cellgov_ps3_abi::lv1::status::{zero_extended, LV1_SUCCESS};
use cellgov_ps3_abi::lv1::storage::{STORAGE_DEVICE_ID_MAX, STORAGE_NOTIFICATION_DEVICE_ID};
use cellgov_ps3_abi::lv1::storage_device_read::{DISK_DEVICE_ID, FLASH_DEVICE_ID};
use cellgov_ps3_abi::lv1::storage_packet::DRIVE_DEVICE_ID;
use cellgov_ps3_abi::lv1::storage_registration::registration;
use cellgov_ps3_abi::lv1::storage_status::{
    storage_status_handler, ASYNC_STATUS_NONE_STATUS, ASYNC_STATUS_NOT_READY_STATUS,
    ASYNC_STATUS_NO_DEVICE_STATUS, ASYNC_STATUS_SLOT_WORD_FLAG,
};

use super::registration::{StorageChange, StorageState};
use super::write::lv1_answer;
use crate::answer::{HypercallAnswer, HypercallDisposition, UnmodelledError};
use crate::group::device_bus::DeviceBusState;
use crate::group::hypercall::Hypercall;
use crate::request::HypercallRequest;

/// The hypercalls this module answers.
pub(crate) const HYPERCALLS: &[Hypercall] = &[Hypercall {
    number: STORAGE_GET_ASYNC_STATUS,
    name: "storage_get_async_status",
    cost: None,
    handler: |request, input| {
        storage_get_async_status(
            request,
            input.firmware,
            input.groups.storage(),
            input.groups.device_bus(),
        )
    },
}];

/// The call at a firmware whose lv1 handler no image read shows.
const UNREAD_FIRMWARE: UnmodelledError =
    UnmodelledError::new("a storage_get_async_status at a firmware whose lv1 handler is not read");

/// The call for an open device whose requests CellGov does not model.
const DEVICE_METHOD: UnmodelledError = UnmodelledError::new(
    "a storage_get_async_status for a storage device other than the drive, the disk and the flash",
);

/// The call for a device from 0 to 6 at a firmware whose storage bus table
/// no source gives.
const UNSOURCED_TABLE: UnmodelledError = UnmodelledError::new(
    "a storage_get_async_status at a firmware whose storage bus table no source gives",
);

/// The call with no completed request, for an open whose r5 makes lv1
/// read the slot word.
///
/// lv1 takes the doubleword at +56 of the partition's open slot
/// [OFW-4.93 lv1 a:0x25606C-0x25609C]. CellGov does not model the
/// doubleword.
const SLOT_WORD: UnmodelledError = UnmodelledError::new(
    "a storage_get_async_status of the notification device that reads the open slot's word",
);

/// Hypercall 249: the status of a completed request of the storage
/// device r3.
///
/// [`device_status`] answers a call for a device from 0 to 6. For device
/// -1, the answer gives the completed request of the lowest tag. It sets
/// r3 = 0, r4 = the tag and r5 = the request's status, and clears r6 to
/// r10. The answer carries the change that removes the request and frees its
/// tag. Other calls get lv1's own r3, zero-extended, with r4 to r10 cleared,
/// in lv1's order:
/// 1. a device id above 6, other than -1, gets
///    [`ASYNC_STATUS_NO_DEVICE_STATUS`];
/// 2. a partition that did not open the storage bus gets
///    [`ASYNC_STATUS_NOT_READY_STATUS`];
/// 3. a partition with no completed request gets
///    [`ASYNC_STATUS_NONE_STATUS`].
///
/// The model makes these assumptions:
/// - Each notification request that the model holds is the game OS
///   partition's. The notification write gives it the kind 0, no memory
///   object and 0 at +32.
/// - The game OS partition's open slot holds the r5 of its open.
///
/// The call is a refusal in these cases:
/// - no lv1 image read shows the handler for `firmware`;
/// - [`device_status`] refuses the call;
/// - the partition has no completed request, and the r5 of its open sets
///   [`ASYNC_STATUS_SLOT_WORD_FLAG`].
pub(crate) fn storage_get_async_status(
    request: &HypercallRequest,
    firmware: Option<&str>,
    requests: &StorageState,
    devices: &DeviceBusState,
) -> HypercallDisposition {
    if firmware.and_then(storage_status_handler).is_none() {
        return UNREAD_FIRMWARE.refusal(request);
    }
    let device = request.r(3);
    if device <= STORAGE_DEVICE_ID_MAX {
        return device_status(request, firmware, requests, devices);
    }
    if device != STORAGE_NOTIFICATION_DEVICE_ID {
        return lv1_answer(ASYNC_STATUS_NO_DEVICE_STATUS);
    }
    let Some(open) = devices.storage_bus_open() else {
        return lv1_answer(ASYNC_STATUS_NOT_READY_STATUS);
    };
    let completed = requests
        .notify_requests()
        .find_map(|r| r.completion.map(|status| (r.tag, status)));
    if let Some((tag, status)) = completed {
        let outputs = [u64::from(tag), status];
        let mut answer = HypercallAnswer::lv1_status(zero_extended(LV1_SUCCESS), outputs);
        answer.push_change(StorageChange::NotifyRequestTaken(tag));
        return HypercallDisposition::Answered(answer);
    }
    if open.r5 & ASYNC_STATUS_SLOT_WORD_FLAG != 0 {
        return SLOT_WORD.refusal(request);
    }
    lv1_answer(ASYNC_STATUS_NONE_STATUS)
}

/// The answer of `storage_get_async_status` for the storage device r3,
/// which is at most [`STORAGE_DEVICE_ID_MAX`].
///
/// The answer gives the device's completed request of the lowest tag, as
/// for device -1. Other calls get lv1's own r3, zero-extended:
/// 1. a device that the bus table does not hold gets
///    [`ASYNC_STATUS_NO_DEVICE_STATUS`];
/// 2. a device that the partition did not open gets
///    [`ASYNC_STATUS_NOT_READY_STATUS`];
/// 3. a device with no completed request gets
///    [`ASYNC_STATUS_NONE_STATUS`].
///
/// The model assumes that the slot word of each open is 0. One function
/// sets a slot word. It is the callback of a media interrupt of the drive,
/// and the declared drive gives none.
///
/// The call is a refusal for an open device other than the drive, the disk
/// and the flash device, and at a firmware whose bus table no source gives.
///
/// Facts: `topic:lv1.storage.device_completion`.
fn device_status(
    request: &HypercallRequest,
    firmware: Option<&str>,
    requests: &StorageState,
    devices: &DeviceBusState,
) -> HypercallDisposition {
    let Some(table) = firmware.and_then(registration) else {
        return UNSOURCED_TABLE.refusal(request);
    };
    let device = request.r(3);
    if table.device(device).is_none() {
        return lv1_answer(ASYNC_STATUS_NO_DEVICE_STATUS);
    }
    if devices.storage_device_open(device).is_none() {
        return lv1_answer(ASYNC_STATUS_NOT_READY_STATUS);
    }
    let completed = match device {
        DISK_DEVICE_ID | FLASH_DEVICE_ID => requests
            .disk_requests()
            .filter(|read| read.device == device)
            .find_map(|read| Some((read.tag, read.completion?)))
            .map(|(tag, status)| (tag, status, StorageChange::DeviceRequestTaken(tag))),
        DRIVE_DEVICE_ID => requests
            .device_commands()
            .find_map(|command| Some((command.tag, command.completion?)))
            .map(|(tag, status)| {
                (
                    tag,
                    status,
                    StorageChange::DeviceCommandTaken { device, tag },
                )
            }),
        _ => return DEVICE_METHOD.refusal(request),
    };
    let Some((tag, status, taken)) = completed else {
        return lv1_answer(ASYNC_STATUS_NONE_STATUS);
    };
    let outputs = [u64::from(tag), status];
    let mut answer = HypercallAnswer::lv1_status(zero_extended(LV1_SUCCESS), outputs);
    answer.push_change(taken);
    HypercallDisposition::Answered(answer)
}

#[cfg(test)]
#[path = "tests/status_tests.rs"]
mod tests;
