//! Hypercall 248, `storage_send_device_command`: the controller query and
//! the packet command of the Blu-ray drive, the ATA command of the disk,
//! and the flush of the flash device.
//!
//! The call returns before the device replies. [`drive`] completes the
//! commands of the drive. The disk completes the flush and the ATA command
//! as it completes a read.
//!
//! Facts: `hcall:storage_send_device_command`, `topic:lv1.storage.request_method`,
//! `topic:lv1.storage.command_dispatcher`, `topic:lv1.storage.disk_command`,
//! `topic:lv1.storage.flash_command`.

use cellgov_mem::GuestMemory;
use cellgov_ps3_abi::lv1::call::STORAGE_SEND_DEVICE_COMMAND;
use cellgov_ps3_abi::lv1::disk_command::{
    disk_command_accepted, ATA_BLOCK_BYTES, ATA_COMMAND, IDENTIFICATION_BYTES,
};
use cellgov_ps3_abi::lv1::status::{zero_extended, LV1_SUCCESS};
use cellgov_ps3_abi::lv1::storage::{STORAGE_DEVICE_ID_MAX, STORAGE_NOTIFICATION_DEVICE_ID};
use cellgov_ps3_abi::lv1::storage_command::{
    command_accepted, storage_command_handler, CONTROLLER_QUERY_COMMAND, FLUSH_COMMAND,
    SEND_COMMAND_BAD_REQUEST_STATUS, SEND_COMMAND_NOT_READY_STATUS, SEND_COMMAND_NO_DEVICE_STATUS,
    SEND_COMMAND_TAGS, SEND_COMMAND_TAGS_FULL_STATUS,
};
use cellgov_ps3_abi::lv1::storage_device_read::{DISK_DEVICE_ID, FLASH_DEVICE_ID};
use cellgov_ps3_abi::lv1::storage_packet::PACKET_COMMAND;
use cellgov_ps3_abi::lv1::storage_registration::registration;

use super::device_read::request_due;
use super::disk;
use super::drive::{self, command_due, COMMAND_BUFFER, DATA_BUFFER, OTHER_COMMAND};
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
    /// The caller's real address space, which holds the two buffers.
    pub memory: &'a GuestMemory,
}

/// The call at a firmware whose lv1 handler no image read shows.
const UNREAD_FIRMWARE: UnmodelledError = UnmodelledError::new(
    "a storage_send_device_command at a firmware whose lv1 handler is not read",
);

/// The call at a firmware whose storage bus table no source gives.
pub(super) const UNSOURCED_TABLE: UnmodelledError = UnmodelledError::new(
    "a storage_send_device_command at a firmware with an unknown storage bus table",
);

/// The call for device -1, from a partition that opened the storage
/// bus.
///
/// The core calls slot 34 of the storage bus object's table
/// [OFW-4.93 lv1 a:0x251D10-0x251D2C]. No read covers that method.
const NOTIFICATION_DEVICE: UnmodelledError = UnmodelledError::new("a storage_send_device_command")
    .when("the device is the notification device")
    .needs("a read of the device's method");

/// The call for an open device whose commands CellGov does not model.
const DEVICE_METHOD: UnmodelledError = UnmodelledError::new(
    "a storage_send_device_command to a storage device other than the drive, the disk and the flash",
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
/// A controller query or a packet command that passes them gets 0 and the
/// lowest free tag of the device in r4. The answer carries the command,
/// which waits for the drive. While no command of the device waits, the
/// call also starts the command, and carries the write of
/// [`drive::start`]. Otherwise lv1 queues the command and starts it when
/// the one before it completes. The ring has a slot for each tag, so it is
/// never full.
///
/// [`ata_command`] answers a command to the disk that passes the numbered
/// checks.
///
/// The model makes these assumptions:
/// - The device's object holds no request that CellGov does not hold.
///   The game OS partition is the only partition that opened device 2.
/// - lv1's policy lets the game OS partition send the two commands.
/// - The device's ring and its controller are idle while no command of
///   the device waits.
/// - The controller takes the command.
///
/// The capture
/// [`CONTROLLER_QUERY_CAPTURE`](cellgov_ps3_abi::lv1::storage_command::CONTROLLER_QUERY_CAPTURE)
/// shows this state after boot: device 2 holds no request tag, the
/// policy passes each command of the partition, and the ring and the
/// controller are idle. It does not show which partitions opened device 2.
///
/// The call is a refusal in these cases:
/// - no lv1 image read shows the handler for `firmware`;
/// - no source gives the bus table for `firmware`;
/// - r3 is -1, and the partition opened the storage bus;
/// - r3 names an open device whose commands CellGov does not model;
/// - CellGov holds no storage for a buffer;
/// - the data buffer ends past the memory region that holds its first
///   byte;
/// - lv1 accepts the command id, and CellGov does not model its command;
/// - the call starts the command, and [`drive::start`] gives an error.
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
    let to_disk = device == DISK_DEVICE_ID;
    if !to_disk && device != handler.query_device {
        return command_refusal(DEVICE_METHOD, request);
    }
    let held = if to_disk {
        state.commands.disk_held_tags()
    } else {
        state.commands.device_held_tags(device)
    };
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
    let accepted = if to_disk {
        disk_command_accepted(command)
    } else {
        command_accepted(command)
    };
    if !accepted {
        return tagged_answer(SEND_COMMAND_BAD_REQUEST_STATUS, tag);
    }
    let command_bytes = u64::from(low_word(request.r(6)));
    let block = match command_bytes {
        0 => 0,
        bytes => match buffer_real(state.regions, rm_size, request.r(5), bytes) {
            BufferPlace::Real(real) => real,
            BufferPlace::Lv1(_) => return tagged_answer(SEND_COMMAND_BAD_REQUEST_STATUS, tag),
            BufferPlace::Unheld => return command_refusal(COMMAND_BUFFER, request),
        },
    };
    let data = checked_data.unwrap_or(0);
    if to_disk {
        if command != ATA_COMMAND {
            return command_refusal(OTHER_COMMAND, request);
        }
        return ata_command(request, state, tag, block, data);
    }
    if ![CONTROLLER_QUERY_COMMAND, PACKET_COMMAND].contains(&command) {
        return command_refusal(OTHER_COMMAND, request);
    }
    drive_command(request, state, tag, block, data)
}

/// The answer for a controller query or a packet command to the drive that
/// passes the checks of [`storage_send_device_command`]: 0 and `tag`. `block`
/// and `data` are the real addresses of the two buffers.
///
/// While no command of the drive waits, the call also makes the checks of
/// [`drive::start`], and it is a refusal for each error of them.
fn drive_command(
    request: &HypercallRequest,
    state: &CommandState<'_>,
    tag: u8,
    block: u64,
    data: u64,
) -> HypercallDisposition {
    // The dispatcher translates the low word of the data length. The
    // request function found the full length in the buffer's region, so
    // the shorter translation finds it too.
    let data_bytes = u64::from(low_word(request.r(8)));
    let held = DeviceCommand {
        device: request.r(3),
        tag,
        command: low_word(request.r(4)),
        data,
        data_bytes,
        data_address: request.r(7),
        block,
        block_bytes: u64::from(low_word(request.r(6))),
        due: command_due(state.commands, request.tick),
        completion: None,
        caller: request.unit,
        pc: request.pc,
    };
    let mut answer = HypercallAnswer::lv1_status(zero_extended(LV1_SUCCESS), [u64::from(tag)]);
    if state.commands.next_device_command().is_none() {
        let (unit, tick) = (request.unit, request.tick);
        match drive::start(&held, state.devices, state.memory, unit, tick) {
            Ok(write) => answer.effects.extend(write),
            Err(error) => return command_refusal(error, request),
        }
    }
    answer.push_change(StorageChange::DeviceCommandStarted(held));
    HypercallDisposition::Answered(answer)
}

/// The answer for an ATA command to the disk that passes the checks of
/// [`storage_send_device_command`]: 0 and `tag`. `block` and `data` are the
/// real addresses of the two buffers.
///
/// The disk holds the command with its reads and writes. While no request of
/// the disk waits, the call also makes the checks of [`disk::start`].
/// Otherwise lv1 starts the command when the request before it completes.
///
/// The model makes these assumptions:
/// - No other partition holds a tag of the disk.
/// - lv1's policy lets the game OS partition send the command. The first
///   record of [`CONTROLLER_QUERY_CAPTURE`](cellgov_ps3_abi::lv1::storage_command::CONTROLLER_QUERY_CAPTURE)
///   passes each command of that partition.
/// - The disk's controller takes the command, and the command ends with no
///   error.
/// - The command takes [`REQUEST_TIME`](super::device_read::REQUEST_TIME),
///   as a read does. No source gives its time.
///
/// The call is a refusal in these cases:
/// - a length is too short;
/// - CellGov holds no storage for the data;
/// - [`disk::start`] gives an error.
///
/// Facts: `topic:lv1.storage.disk_command`.
fn ata_command(
    request: &HypercallRequest,
    state: &CommandState<'_>,
    tag: u8,
    block: u64,
    data: u64,
) -> HypercallDisposition {
    // The case reads the low words of both lengths
    // [OFW-4.93 lv1 a:0x26F790-0x26F7A0] [OFW-4.93 lv1 a:0x26EDE4].
    if low_word(request.r(6)) < ATA_BLOCK_BYTES as u32 {
        return command_refusal(disk::SHORT_BLOCK, request);
    }
    if low_word(request.r(8)) < IDENTIFICATION_BYTES as u32 {
        return command_refusal(disk::SHORT_DATA, request);
    }
    if !state.memory.holds(data, IDENTIFICATION_BYTES as u64) {
        return command_refusal(DATA_BUFFER, request);
    }
    let held = StorageRequest {
        kind: StorageRequestKind::Ata {
            block,
            data_address: request.r(7),
        },
        device: DISK_DEVICE_ID,
        tag,
        region: 0,
        start: 0,
        count: 0,
        flags: 0,
        buffer: data,
        due: request_due(state.commands, request.tick),
        completion: None,
        caller: request.unit,
        pc: request.pc,
    };
    if state.commands.next_disk_request().is_none() {
        if let Err(error) = disk::start(&held, state.devices, state.memory) {
            return command_refusal(error, request);
        }
    }
    let mut answer = HypercallAnswer::lv1_status(zero_extended(LV1_SUCCESS), [u64::from(tag)]);
    answer.push_change(StorageChange::DeviceRequested(held));
    HypercallDisposition::Answered(answer)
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

#[cfg(test)]
#[path = "tests/command_tests.rs"]
mod tests;
