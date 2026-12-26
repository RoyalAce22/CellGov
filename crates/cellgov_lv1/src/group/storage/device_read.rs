//! A `storage_read` of a storage device from 0 to 6, and the completion of
//! its request.
//!
//! lv1 gives the request a tag and returns. The disk completes the request
//! later: lv1 then marks it completed and gives an event on the port of the
//! device that the partition named.
//!
//! Facts: `topic:lv1.storage.device_read`, `topic:lv1.storage.device_request`,
//! `topic:lv1.storage.device_completion`.

use cellgov_effects::{Effect, WritePayload};
use cellgov_event::UnitId;
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory};
use cellgov_ps3_abi::lv1::call::STORAGE_READ;
use cellgov_ps3_abi::lv1::ppe::game_os_logical_ppe_id;
use cellgov_ps3_abi::lv1::status::{zero_extended, LV1_SUCCESS};
use cellgov_ps3_abi::lv1::storage_command::FLUSH_COMMAND;
use cellgov_ps3_abi::lv1::storage_device_read::{
    device_read_check, DeviceReadCheck, DEVICE_COMPLETION_STATUS, DEVICE_READ_ALL_REGIONS_FLAG,
    DEVICE_READ_NULL_BUFFER_STATUS, DEVICE_READ_THROUGH_DEVICE_0_FLAG,
    DEVICE_REQUEST_TAGS_FULL_STATUS, DISK_DEVICE_ID, FLASH_DEVICE_ID, FLASH_REQUEST_TAG_BIT,
};
use cellgov_ps3_abi::lv1::storage_read::{
    STORAGE_READ_NOT_READY_STATUS, STORAGE_READ_NO_DEVICE_STATUS,
};
use cellgov_ps3_abi::lv1::storage_region_acl::region_access_lists;
use cellgov_ps3_abi::lv1::storage_registration::{registration, STORAGE_BUS_ID};
use cellgov_time::{usec_to_ticks, GuestTicks};

use super::registration::{StorageChange, StorageRequest, StorageRequestKind, StorageState};
use super::write::{buffer_real, lv1_answer, BufferPlace, NotifyState};
use crate::answer::{HypercallAnswer, HypercallDisposition, HypercallRefusal, UnmodelledError};
use crate::device_interrupt::DeviceInterruptAnswer;
use crate::external::wake_returns;
use crate::group::device_bus::{DeviceBusState, OpenDevice};
use crate::group::interrupt::raise::{self, Caller, RaiseOrigin, RaiseState};
use crate::group::memory::region::real_mode_size;
use crate::group::state::{GroupStates, StateChange};
use crate::interprocessor::RunningThreads;
use crate::request::HypercallRequest;
use crate::return_path::SavedMsrs;
use crate::sector_source::{MissingSectors, SectorSources};

/// The guest time that the disk takes for one request.
///
/// No source gives the time of a request on the console. CellGov declares
/// this value. It is longer than the caller's own work after the call, so
/// the caller records the tag before the event comes.
pub(crate) const REQUEST_TIME: GuestTicks = GuestTicks::new(usec_to_ticks(100));

/// The read at a firmware whose bus table or region access entries no
/// source gives.
const UNSOURCED_TABLE: UnmodelledError = UnmodelledError::new(
    "a storage_read at a firmware whose storage device regions no source gives",
);

/// The read of an open device other than the disk and the flash device.
const DEVICE_METHOD: UnmodelledError =
    UnmodelledError::new("a storage_read of a storage device other than the disk and the flash");

/// The read whose flags count each region of lv1's list.
const ALL_REGIONS: UnmodelledError =
    UnmodelledError::new("a storage_read with flag bit 32, which counts the hidden regions");

/// The read of a region that gives the partition no read right.
///
/// See [`DeviceReadCheck::NoReadRight`].
const NO_READ_RIGHT: UnmodelledError = UnmodelledError::new(
    "a storage_read of a region that gives the partition no read right, whose check is not read",
);

/// The read that passes lv1's checks with a flag bit other than
/// [`DEVICE_READ_THROUGH_DEVICE_0_FLAG`] set. No image read shows what
/// those bits change.
const FLAGS: UnmodelledError =
    UnmodelledError::new("a storage_read of a storage device with a flag bit other than bit 2 set");

/// The read whose buffer CellGov holds no storage for.
const BUFFER: UnmodelledError = UnmodelledError::new(
    "a storage_read of a storage device whose buffer CellGov holds no storage for",
);

/// The read whose buffer ends past the memory region of its first byte.
///
/// lv1 refuses the buffer only when no DMA mapping of the disk's
/// controller holds its first byte.
const BUFFER_PAST_REGION: UnmodelledError = UnmodelledError::new(
    "a storage_read of a storage device whose buffer ends past its memory region",
);

/// The read whose buffer no one DMA mapping of the disk or the flash device
/// holds in full.
///
/// lv1 accepts such a buffer when a mapping holds its first byte, or when
/// its memory region holds it. No image read shows how the controller's
/// transfer to the unmapped bytes ends.
///
/// Facts: `topic:lv1.storage.device_request`.
const UNMAPPED_BUFFER: UnmodelledError = UnmodelledError::new(
    "a storage_read of a storage device whose buffer no DMA mapping of the disk holds in full",
);

/// The completion of a request whose writes reach a device register file.
const UNSETTLED: UnmodelledError = UnmodelledError::new(
    "the completion of a storage request with a memory write that a device register file cannot settle",
);

/// The answer of `storage_read` for the storage device r3, which is at most
/// [`STORAGE_DEVICE_ID_MAX`](cellgov_ps3_abi::lv1::storage::STORAGE_DEVICE_ID_MAX).
///
/// A read that fails one of lv1's checks gets lv1's own r3, zero-extended:
/// 1. a device that the bus table does not hold gets
///    [`STORAGE_READ_NO_DEVICE_STATUS`];
/// 2. a device that the partition did not open gets
///    [`STORAGE_READ_NOT_READY_STATUS`];
/// 3. a region, a range or flags that the read method refuses get the
///    status of [`device_read_check`];
/// 4. a read while requests hold every tag of the disk gets
///    [`DEVICE_REQUEST_TAGS_FULL_STATUS`];
/// 5. a buffer at address 0 gets [`DEVICE_READ_NULL_BUFFER_STATUS`], with
///    the freed tag in r4.
///
/// A read that passes these checks gets 0 in r3 and the lowest free tag in
/// r4. The model refuses a read that it does not cover. The disk serves the
/// requests one at a time, in the order of the calls, and each takes
/// [`REQUEST_TIME`]. A read of no sectors completes in the call.
///
/// The model makes these assumptions:
/// - The caller is the game OS partition.
/// - The disk's own range check passes. Each region ends inside its
///   device, and the flash device's region of the disk has the size of
///   the flash device. The capture
///   [`CREATE_REGION_CAPTURE`](cellgov_ps3_abi::lv1::storage_region::CREATE_REGION_CAPTURE)
///   shows these regions after boot.
/// - No other partition holds a tag of the disk. No source shows the
///   requests of partition 1.
pub(super) fn device_read(
    request: &HypercallRequest,
    firmware: Option<&str>,
    state: &NotifyState<'_>,
) -> HypercallDisposition {
    let tables = firmware
        .and_then(registration)
        .zip(firmware.and_then(region_access_lists));
    let Some((table, lists)) = tables else {
        return UNSOURCED_TABLE.refusal(request);
    };
    let id = request.r(3);
    let Some(device) = table.device(id) else {
        return lv1_answer(STORAGE_READ_NO_DEVICE_STATUS);
    };
    if state.devices.storage_device_open(id).is_none() {
        return lv1_answer(STORAGE_READ_NOT_READY_STATUS);
    }
    let access = lists
        .device(id)
        .filter(|_| [DISK_DEVICE_ID, FLASH_DEVICE_ID].contains(&id));
    let Some(access) = access else {
        return DEVICE_METHOD.refusal(request);
    };
    let [region, start, count, flags, buffer] = [4, 5, 6, 7, 8].map(|r| request.r(r));
    if flags & DEVICE_READ_ALL_REGIONS_FLAG != 0 {
        return ALL_REGIONS.refusal(request);
    }
    match device_read_check(device, access, region, start, count, flags) {
        DeviceReadCheck::Refused(status) => return lv1_answer(status),
        DeviceReadCheck::NoReadRight => return NO_READ_RIGHT.refusal(request),
        DeviceReadCheck::Accepted if flags & !DEVICE_READ_THROUGH_DEVICE_0_FLAG != 0 => {
            return FLAGS.refusal(request)
        }
        DeviceReadCheck::Accepted => {}
    }
    let Some(tag) = state.requests.free_disk_tag() else {
        return lv1_answer(DEVICE_REQUEST_TAGS_FULL_STATUS);
    };
    // The check kept the count inside the region, so the product fits.
    let bytes = count * device.blk_size;
    let rm_size = firmware.and_then(real_mode_size);
    let real = match buffer_real(state.regions, rm_size, buffer, bytes) {
        // lv1 checks no buffer for a read of no sectors.
        _ if count == 0 => 0,
        BufferPlace::Real(real) if state.memory.holds(real, bytes) => real,
        BufferPlace::Real(_) | BufferPlace::Unheld => return BUFFER.refusal(request),
        BufferPlace::Lv1(_) => return BUFFER_PAST_REGION.refusal(request),
    };
    if buffer == 0 {
        return null_buffer_answer(id, tag);
    }
    let mut read = StorageRequest {
        kind: StorageRequestKind::Read,
        device: id,
        tag,
        region,
        start,
        count,
        flags,
        buffer: real,
        due: request.tick,
        completion: None,
        caller: request.unit,
        pc: request.pc,
    };
    let mut answer = HypercallAnswer::lv1_status(zero_extended(LV1_SUCCESS), [u64::from(tag)]);
    if count == 0 {
        return completed_in_call(request, state, read, answer);
    }
    if !disk_mapped(state.devices, buffer, bytes) {
        return UNMAPPED_BUFFER.refusal(request);
    }
    read.due = request_due(state.requests, request.tick);
    answer.push_change(StorageChange::DeviceRequested(read));
    HypercallDisposition::Answered(answer)
}

/// The guest time at which the disk completes a request that it takes at
/// `tick`, after each request of `requests` that waits.
pub(super) fn request_due(requests: &StorageState, tick: GuestTicks) -> GuestTicks {
    let started = requests
        .last_completion()
        .map_or(tick, |last| last.max(tick));
    started.saturating_add(REQUEST_TIME)
}

/// The answer for a read into a buffer at address 0: lv1's status, with
/// the freed tag in r4.
fn null_buffer_answer(device: u64, tag: u8) -> HypercallDisposition {
    let mark = if device == FLASH_DEVICE_ID {
        FLASH_REQUEST_TAG_BIT
    } else {
        0
    };
    HypercallDisposition::Answered(HypercallAnswer::lv1_status(
        zero_extended(DEVICE_READ_NULL_BUFFER_STATUS),
        [mark | u64::from(tag)],
    ))
}

/// The answer for `read`, a read of no sectors, which the disk completes in
/// the call. `answer` is the call's answer so far.
fn completed_in_call(
    request: &HypercallRequest,
    state: &NotifyState<'_>,
    mut read: StorageRequest,
    mut answer: HypercallAnswer,
) -> HypercallDisposition {
    read.completion = Some(DEVICE_COMPLETION_STATUS);
    answer.push_change(StorageChange::DeviceRequested(read));
    if let Some(port) = state.devices.storage_device_port(read.device) {
        if let Err(error) = raise::event(request.into(), &state.raise, port.port, &mut answer) {
            return error.refusal(request);
        }
    }
    HypercallDisposition::Answered(answer)
}

/// Whether one DMA mapping of the disk or the flash device holds all of the
/// `bytes` bytes at `buffer`.
fn disk_mapped(devices: &DeviceBusState, buffer: u64, bytes: u64) -> bool {
    // Both devices give lv1 the DMA device of the disk's controller, so a
    // mapping for one of them serves the other
    // [OFW-4.93 lv1 a:0x25D640-0x25D668] [OFW-4.93 lv1 a:0x26D9D8-0x26D9E4].
    [DISK_DEVICE_ID, FLASH_DEVICE_ID]
        .into_iter()
        .flat_map(|device| {
            devices.mappings_of(OpenDevice {
                bus: STORAGE_BUS_ID,
                device,
            })
        })
        .any(|mapping| {
            buffer
                .checked_sub(mapping.lpar_address)
                .and_then(|offset| mapping.length.checked_sub(offset))
                .is_some_and(|left| bytes <= left)
        })
}

/// The end of the disk's work on the request that is due, as the runtime
/// gives it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StorageCompletion {
    /// The unit that the memory writes carry.
    pub unit: UnitId,
    /// The guest time of the completion.
    pub tick: GuestTicks,
}

impl StorageRequest {
    /// The refusal of the completion of this request, which names the
    /// hypercall that made the request.
    pub(crate) fn refusal(&self, what: &'static str) -> HypercallRefusal {
        match self.kind {
            StorageRequestKind::Read => HypercallRefusal::UnmodelledInput {
                number: STORAGE_READ,
                unit: self.caller,
                pc: self.pc,
                what,
            },
            StorageRequestKind::Flush => HypercallRefusal::StorageCommand {
                unit: self.caller,
                pc: self.pc,
                device: self.device,
                command: FLUSH_COMMAND,
                what,
            },
        }
    }
}

/// The bytes that the disk transfers for `read`, from the source of the
/// request's region.
///
/// # Errors
///
/// Returns a [`MissingSectors`] in these cases:
/// - no source of `sources` holds the region;
/// - `read` does not set [`DEVICE_READ_THROUGH_DEVICE_0_FLAG`];
/// - the source gives no bytes.
pub(crate) fn transfer(
    read: StorageRequest,
    firmware: Option<&str>,
    sources: &SectorSources,
) -> Result<Vec<u8>, MissingSectors> {
    let (device, region) = (read.device, read.region);
    // The call kept the sectors inside the region, so the length is known.
    let bytes = firmware
        .and_then(registration)
        .and_then(|table| table.device(device))
        .and_then(|table| table.blk_size.checked_mul(read.count))
        .and_then(|bytes| usize::try_from(bytes).ok());
    let (source, bytes) = sources
        .get(device, region)
        .zip(bytes)
        .ok_or(MissingSectors::NoSource { device, region })?;
    if read.flags & DEVICE_READ_THROUGH_DEVICE_0_FLAG == 0 {
        return Err(MissingSectors::FlagClear { device, region });
    }
    let mut bytes = vec![0; bytes];
    source
        .read(read.start, &mut bytes)
        .map_err(|source| MissingSectors::Source {
            device,
            region,
            source,
        })?;
    Ok(bytes)
}

/// The disk's write of `bytes`, the sectors of `read`, to the buffer.
///
/// # Errors
///
/// Returns a [`HypercallRefusal::UnmodelledInput`] that names the
/// `storage_read` of the request, when a register file of `memory` cannot
/// settle the write.
pub(crate) fn sector_write(
    event: &StorageCompletion,
    read: StorageRequest,
    bytes: Vec<u8>,
    memory: &GuestMemory,
) -> Result<Effect, HypercallRefusal> {
    let range = ByteRange::new(GuestAddr::new(read.buffer), bytes.len() as u64)
        .ok_or(read.refusal(BUFFER.what))?;
    if memory.unsettled_by(&[range], &[]).is_some() {
        return Err(read.refusal(UNSETTLED.what));
    }
    Ok(Effect::SharedWriteIntent {
        range,
        bytes: WritePayload::new(bytes),
        source: event.unit,
        source_time: event.tick,
    })
}

/// What lv1 does after the disk's work on the request `read`, with the
/// group changes that the hypervisor applies.
///
/// lv1 runs this part after the transfer of a read ends
/// [OFW-4.93 lv1 a:0x264E44-0x264E68] [OFW-4.93 lv1 a:0x270B04-0x270B50],
/// so `memory` holds the sectors. When the buffer covers the mask of a
/// registered interrupt state bitmap, the event tests the mask from the
/// sectors
/// [OFW-4.93 lv1 a:0x256498-0x25654C] [OFW-4.93 lv1 a:0x2C6680-0x2C668C].
///
/// A flush has a callback of its own, which gives its status to the same
/// completion function [OFW-4.93 lv1 a:0x26FB18-0x26FB5C].
///
/// The changes complete the request and give lv1's event on the port that
/// the partition connected to the device, when it connected one.
///
/// # Errors
///
/// Returns the request's [`StorageRequest::refusal`] in these cases:
/// - lv1's event, or the return of a woken or signalled thread, is a case
///   that the model does not cover;
/// - a register file of `memory` cannot settle the event's writes.
pub(crate) fn completion_entry(
    event: &StorageCompletion,
    read: StorageRequest,
    firmware: Option<&str>,
    groups: &GroupStates,
    memory: &GuestMemory,
    msrs: &SavedMsrs,
    running: &RunningThreads,
) -> Result<(DeviceInterruptAnswer, Vec<StateChange>), HypercallRefusal> {
    let refusal = |error: UnmodelledError| read.refusal(error.what);
    // The r3 and the return path of this answer reach no thread.
    let mut answer = HypercallAnswer::lv1_status(zero_extended(LV1_SUCCESS), []);
    answer.push_change(StorageChange::DeviceRequested(StorageRequest {
        completion: Some(DEVICE_COMPLETION_STATUS),
        ..read
    }));
    let interrupt = groups.interrupt();
    let state = RaiseState {
        bitmaps: interrupt.bitmaps(),
        ports: interrupt.ports(),
        paused: interrupt.paused(),
        storage: memory,
    };
    let origin = RaiseOrigin {
        caller: Caller::Device,
        unit: event.unit,
        tick: event.tick,
    };
    if let Some(port) = groups.device_bus().storage_device_port(read.device) {
        raise::event(origin, &state, port.port, &mut answer).map_err(refusal)?;
    }
    let ppe_id = firmware.and_then(game_os_logical_ppe_id);
    let (resumed, interrupted) =
        wake_returns(ppe_id, groups, memory, msrs, running, &answer.changes).map_err(refusal)?;
    let writes: Vec<ByteRange> = answer
        .effects
        .iter()
        .filter_map(|effect| match effect {
            Effect::SharedWriteIntent { range, .. } => Some(*range),
            _ => None,
        })
        .collect();
    if memory.unsettled_by(&writes, &[]).is_some() {
        return Err(refusal(UNSETTLED));
    }
    let done = DeviceInterruptAnswer {
        effects: answer.effects,
        resumed,
        interrupted,
    };
    Ok((done, answer.changes))
}

#[cfg(test)]
#[path = "tests/device_read_tests.rs"]
mod tests;
