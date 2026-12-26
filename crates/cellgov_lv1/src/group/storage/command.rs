//! Hypercall 248, `storage_send_device_command`: the controller query of
//! storage device 2, and the flush of the flash device.
//!
//! The call returns before the device replies. The model keeps the query
//! pending and sends no completion event. The disk completes the flush as
//! it completes a read.
//!
//! Facts: `hcall:storage_send_device_command`, `topic:lv1.storage.request_method`,
//! `topic:lv1.storage.command_dispatcher`, `topic:lv1.storage.controller_query`,
//! `topic:lv1.storage.flash_command`.

use cellgov_effects::{Effect, WritePayload};
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory};
use cellgov_ps3_abi::lv1::call::STORAGE_SEND_DEVICE_COMMAND;
use cellgov_ps3_abi::lv1::status::{zero_extended, LV1_SUCCESS};
use cellgov_ps3_abi::lv1::storage::{STORAGE_DEVICE_ID_MAX, STORAGE_NOTIFICATION_DEVICE_ID};
use cellgov_ps3_abi::lv1::storage_command::{
    command_accepted, storage_command_handler, CONTROLLER_QUERY_COMMAND,
    CONTROLLER_QUERY_DATA_BYTES, FLUSH_COMMAND, SEND_COMMAND_BAD_REQUEST_STATUS,
    SEND_COMMAND_NOT_READY_STATUS, SEND_COMMAND_NO_DEVICE_STATUS, SEND_COMMAND_TAGS,
    SEND_COMMAND_TAGS_FULL_STATUS,
};
use cellgov_ps3_abi::lv1::storage_device_read::FLASH_DEVICE_ID;
use cellgov_ps3_abi::lv1::storage_registration::registration;

use super::device_read::request_due;
use super::registration::{
    DeviceCommand, StorageChange, StorageRequest, StorageRequestKind, StorageState,
};
use super::write::{buffer_real, lv1_answer, BufferPlace};
use crate::answer::{HypercallAnswer, HypercallDisposition, HypercallRefusal, UnmodelledError};
use crate::group::device_bus::DeviceBusState;
use crate::group::hypercall::Hypercall;
use crate::group::memory::region::{real_mode_size, MemoryState};
use crate::request::HypercallRequest;

/// The hypercalls this module answers.
pub(crate) const HYPERCALLS: &[Hypercall] = &[Hypercall {
    number: STORAGE_SEND_DEVICE_COMMAND,
    name: "storage_send_device_command",
    cost: None,
    handler: |request, input| {
        storage_send_device_command(
            request,
            input.firmware,
            &CommandState {
                commands: input.groups.storage(),
                devices: input.groups.device_bus(),
                regions: input.groups.memory().regions(),
                memory: input.storage,
            },
        )
    },
}];

/// The state that the hypervisor holds for a device command.
pub(crate) struct CommandState<'a> {
    /// The device commands that lv1 holds for the partition.
    pub commands: &'a StorageState,
    /// The storage bus open and the storage device opens.
    pub devices: &'a DeviceBusState,
    /// The partition's memory regions, which locate the buffers.
    pub regions: &'a MemoryState,
    /// The caller's real address space, which holds the data buffer.
    pub memory: &'a GuestMemory,
}

/// The call at a firmware whose lv1 handler no image read shows.
const UNREAD_FIRMWARE: UnmodelledError = UnmodelledError::new(
    "a storage_send_device_command at a firmware whose lv1 handler is not read",
);

/// The call at a firmware whose storage bus table no source gives.
const UNSOURCED_TABLE: UnmodelledError = UnmodelledError::new(
    "a storage_send_device_command at a firmware whose storage bus table no source gives",
);

/// The call for device -1, from a partition that opened the storage
/// bus.
///
/// The core calls slot 34 of the storage bus object's table
/// [OFW-4.93 lv1 a:0x251D10-0x251D2C]. No read covers that method.
const NOTIFICATION_DEVICE: UnmodelledError = UnmodelledError::new(
    "a storage_send_device_command to the notification device, whose method is not read",
);

/// The call for an open device whose commands CellGov does not model.
const DEVICE_METHOD: UnmodelledError = UnmodelledError::new(
    "a storage_send_device_command to a storage device other than device 2 and the flash",
);

/// The call whose command buffer CellGov holds no storage for.
const COMMAND_BUFFER: UnmodelledError = UnmodelledError::new(
    "a storage_send_device_command whose command buffer CellGov holds no storage for",
);

/// The call whose data buffer CellGov holds no storage for.
const DATA_BUFFER: UnmodelledError = UnmodelledError::new(
    "a storage_send_device_command whose data buffer CellGov holds no storage for",
);

/// The call whose data buffer ends past the memory region that holds its
/// first byte.
///
/// lv1 refuses the buffer only when a list of addresses of the device
/// does not hold its address. CellGov models no such list.
///
/// Facts: `topic:lv1.storage.request_method`.
const DATA_PAST_REGION: UnmodelledError = UnmodelledError::new(
    "a storage_send_device_command whose data buffer ends past its memory region",
);

/// The call with an accepted command id other than the controller
/// query.
///
/// The dispatcher asks lv1's policy, and starts the command through its
/// own case of the table at 0x2721B8
/// [OFW-4.93 lv1 a:0x272198-0x2721B4]. No read covers those cases.
const OTHER_COMMAND: UnmodelledError =
    UnmodelledError::new("a storage_send_device_command of a command id whose case is not read");

/// The call while a command of the device waits for the controller.
///
/// The dispatcher queues the command in its ring of command slots
/// [OFW-4.93 lv1 a:0x272D48-0x272DCC]. CellGov models no ring.
const QUEUED: UnmodelledError = UnmodelledError::new(
    "a storage_send_device_command while a command of the device waits for its controller",
);

/// The controller query whose data buffer is short or untranslated.
///
/// lv1 completes the request in the call
/// [OFW-4.93 lv1 a:0x27227C-0x2722A8]. No read covers the device's
/// completion state.
const SHORT_DATA: UnmodelledError =
    UnmodelledError::new("a controller query whose data buffer is short or untranslated");

/// The flush of the flash device that names a command or a data buffer.
///
/// The 4.93 kernel's flush names none. lv1 checks both buffers before it
/// starts the flush, which reads neither.
const FLUSH_BUFFER: UnmodelledError =
    UnmodelledError::new("a flush of the flash device that names a command or a data buffer");

/// The low word of `value`, which lv1 reads with a 32-bit compare.
fn low_word(value: u64) -> u32 {
    (value & u64::from(u32::MAX)) as u32
}

/// The refusal of `request` for the case `error`, with the device and
/// the command that the call names.
fn command_refusal(error: UnmodelledError, request: &HypercallRequest) -> HypercallDisposition {
    HypercallDisposition::Refused(HypercallRefusal::StorageCommand {
        unit: request.unit,
        pc: request.pc,
        device: request.r(3),
        command: low_word(request.r(4)),
        what: error.what,
    })
}

/// Returns lv1's zero-extended status in r3 and the allocated tag in r4.
///
/// Once lv1 assigns a tag, it returns that tag even if the request fails.
///
/// Facts: `topic:lv1.storage.request_method`, `topic:lv1.storage.command_dispatcher`.
fn tagged_answer(status: i64, tag: u8) -> HypercallDisposition {
    HypercallDisposition::Answered(HypercallAnswer::lv1_status(
        zero_extended(status),
        [u64::from(tag)],
    ))
}

/// Hypercall 248: the command r4 to the storage device r3.
///
/// [`flash_command`] answers a call for the open flash device. The rest of
/// this comment describes each other call.
///
/// A call that fails one of lv1's checks gets lv1's own r3,
/// zero-extended, with r4 to r10 cleared except where step 4 says, in
/// lv1's order:
/// 1. a device id above 6 other than -1, or a device that the bus table
///    does not hold, gets [`SEND_COMMAND_NO_DEVICE_STATUS`];
/// 2. a device that the partition did not open gets
///    [`SEND_COMMAND_NOT_READY_STATUS`];
/// 3. a call while requests hold each tag of the device gets
///    [`SEND_COMMAND_TAGS_FULL_STATUS`]. The call is then a refusal when
///    the request function's check could refuse its data buffer;
/// 4. a command id that lv1 does not accept, or a command buffer that
///    the translation refuses, gets [`SEND_COMMAND_BAD_REQUEST_STATUS`],
///    with the lowest free tag of the device in r4.
///
/// A controller query that passes them gets 0 and the lowest free tag of
/// the device in r4. The answer carries these effects and changes:
/// - the write of 0 to the three words at +0, +4 and +8 of the data
///   buffer;
/// - the command, which waits for the controller's reply.
///
/// The model makes these assumptions:
/// - The device's object holds no request that CellGov does not hold.
///   The game OS partition is the only partition that opened device 2.
/// - lv1's policy lets the game OS partition send the controller query.
/// - The device's ring and its controller are idle while no command of
///   the device waits. So the dispatcher starts the command in the call.
/// - The controller takes the query.
///
/// The capture
/// [`CONTROLLER_QUERY_CAPTURE`](cellgov_ps3_abi::lv1::storage_command::CONTROLLER_QUERY_CAPTURE)
/// shows this state after boot: device 2 holds no request tag, the
/// policy passes the query, and the ring and the controller are idle.
/// It does not show which partitions opened device 2.
///
/// The call is a refusal in these cases:
/// - no lv1 image read shows the handler for `firmware`;
/// - no source gives the bus table for `firmware`;
/// - r3 is -1, and the partition opened the storage bus;
/// - r3 names an open device whose commands CellGov does not model;
/// - CellGov holds no storage for a buffer;
/// - the data buffer ends past the memory region that holds its first
///   byte;
/// - the command id is not the controller query;
/// - a command of the device waits;
/// - the data buffer is short or untranslated.
pub(crate) fn storage_send_device_command(
    request: &HypercallRequest,
    firmware: Option<&str>,
    state: &CommandState<'_>,
) -> HypercallDisposition {
    let Some(handler) = firmware.and_then(storage_command_handler) else {
        return command_refusal(UNREAD_FIRMWARE, request);
    };
    let device = request.r(3);
    if device == STORAGE_NOTIFICATION_DEVICE_ID {
        if state.devices.storage_bus_open().is_none() {
            return lv1_answer(SEND_COMMAND_NOT_READY_STATUS);
        }
        return command_refusal(NOTIFICATION_DEVICE, request);
    }
    let Some(table) = firmware.and_then(registration) else {
        return command_refusal(UNSOURCED_TABLE, request);
    };
    if device > STORAGE_DEVICE_ID_MAX || table.device(device).is_none() {
        return lv1_answer(SEND_COMMAND_NO_DEVICE_STATUS);
    }
    if state.devices.storage_device_open(device).is_none() {
        return lv1_answer(SEND_COMMAND_NOT_READY_STATUS);
    }
    if device == FLASH_DEVICE_ID {
        return flash_command(request, state.commands);
    }
    if device != handler.query_device {
        return command_refusal(DEVICE_METHOD, request);
    }
    let held = state.commands.device_held_tags(device);
    let Some(tag) = (0..SEND_COMMAND_TAGS).find(|&tag| held & (1 << tag) == 0) else {
        return lv1_answer(SEND_COMMAND_TAGS_FULL_STATUS);
    };
    let rm_size = firmware.and_then(real_mode_size);
    let checked_data = match request.r(8) {
        0 => None,
        full => match buffer_real(state.regions, rm_size, request.r(7), full) {
            BufferPlace::Real(real) => Some(real),
            BufferPlace::Lv1(_) => return command_refusal(DATA_PAST_REGION, request),
            BufferPlace::Unheld => return command_refusal(DATA_BUFFER, request),
        },
    };
    let command = low_word(request.r(4));
    if !command_accepted(command) {
        return tagged_answer(SEND_COMMAND_BAD_REQUEST_STATUS, tag);
    }
    let command_bytes = u64::from(low_word(request.r(6)));
    if command_bytes != 0 {
        match buffer_real(state.regions, rm_size, request.r(5), command_bytes) {
            BufferPlace::Real(_) => {}
            BufferPlace::Lv1(_) => return tagged_answer(SEND_COMMAND_BAD_REQUEST_STATUS, tag),
            BufferPlace::Unheld => return command_refusal(COMMAND_BUFFER, request),
        }
    }
    // The dispatcher translates the low word of the data length. The
    // request function found the full length in the buffer's region, so
    // the shorter translation finds it too.
    let data_bytes = u64::from(low_word(request.r(8)));
    let data = checked_data.filter(|_| data_bytes != 0);
    if command != CONTROLLER_QUERY_COMMAND {
        return command_refusal(OTHER_COMMAND, request);
    }
    if held != 0 {
        return command_refusal(QUEUED, request);
    }
    let Some(data) = data.filter(|_| data_bytes >= CONTROLLER_QUERY_DATA_BYTES) else {
        return command_refusal(SHORT_DATA, request);
    };
    controller_query(request, state.memory, device, tag, data, data_bytes)
}

/// The answer for the command r4 to the open flash device.
///
/// lv1 compares all of r4, and refuses each command other than
/// [`FLUSH_COMMAND`] before it gives the request a tag. It then gives the
/// tag, or [`SEND_COMMAND_TAGS_FULL_STATUS`], before it checks a buffer. The
/// disk holds the flush with its reads and writes, and serves it in the
/// order of the calls.
///
/// The model makes these assumptions:
/// - No other partition holds a tag of the disk.
/// - lv1's policy lets the game OS partition send the flush. The first
///   record of [`CONTROLLER_QUERY_CAPTURE`](cellgov_ps3_abi::lv1::storage_command::CONTROLLER_QUERY_CAPTURE)
///   passes each command of that partition.
/// - The disk's controller takes the flush, and the flush ends with no
///   error. lv1 gives the partition the controller's status.
/// - The flush takes [`REQUEST_TIME`](super::device_read::REQUEST_TIME), as
///   a read does. No source gives its time.
///
/// Facts: `topic:lv1.storage.flash_command`, `topic:lv1.storage.request_method`.
fn flash_command(request: &HypercallRequest, requests: &StorageState) -> HypercallDisposition {
    if request.r(4) != u64::from(FLUSH_COMMAND) {
        return lv1_answer(SEND_COMMAND_BAD_REQUEST_STATUS);
    }
    let Some(tag) = requests.free_disk_tag() else {
        return lv1_answer(SEND_COMMAND_TAGS_FULL_STATUS);
    };
    // lv1 tests the full data length and the low word of the command length
    // [OFW-4.93 lv1 a:0x2539D0-0x2539D4] [OFW-4.93 lv1 a:0x256DDC]
    // [OFW-4.93 lv1 a:0x26F794-0x26F7A0].
    if low_word(request.r(6)) != 0 || request.r(8) != 0 {
        return command_refusal(FLUSH_BUFFER, request);
    }
    let mut answer = HypercallAnswer::lv1_status(zero_extended(LV1_SUCCESS), [u64::from(tag)]);
    answer.push_change(StorageChange::DeviceRequested(StorageRequest {
        kind: StorageRequestKind::Flush,
        device: FLASH_DEVICE_ID,
        tag,
        region: 0,
        start: 0,
        count: 0,
        flags: 0,
        buffer: 0,
        due: request_due(requests, request.tick),
        completion: None,
        caller: request.unit,
        pc: request.pc,
    }));
    HypercallDisposition::Answered(answer)
}

/// lv1's start of the controller query under `tag` on `device`, whose
/// data buffer of `data_bytes` bytes is at the real address `data`.
///
/// The query is a refusal when `memory` does not hold the three words.
fn controller_query(
    request: &HypercallRequest,
    memory: &GuestMemory,
    device: u64,
    tag: u8,
    data: u64,
    data_bytes: u64,
) -> HypercallDisposition {
    let words = ByteRange::new(GuestAddr::new(data), CONTROLLER_QUERY_DATA_BYTES)
        .filter(|_| memory.holds(data, CONTROLLER_QUERY_DATA_BYTES));
    let Some(range) = words else {
        return command_refusal(DATA_BUFFER, request);
    };
    let mut answer = HypercallAnswer::lv1_status(zero_extended(LV1_SUCCESS), [u64::from(tag)]);
    answer.effects.push(Effect::SharedWriteIntent {
        range,
        bytes: WritePayload::new(vec![0; 12]),
        source: request.unit,
        source_time: request.tick,
    });
    answer.push_change(StorageChange::DeviceCommandStarted(DeviceCommand {
        device,
        tag,
        command: CONTROLLER_QUERY_COMMAND,
        data,
        data_bytes,
    }));
    HypercallDisposition::Answered(answer)
}

#[cfg(test)]
#[path = "tests/command_tests.rs"]
mod tests;
