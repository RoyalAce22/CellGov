//! A `storage_read` of a storage device from 0 to 6, the checks that it
//! shares with a `storage_write`, and the completion of a request.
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
use cellgov_ps3_abi::lv1::call::{STORAGE_READ, STORAGE_WRITE};
use cellgov_ps3_abi::lv1::disk_command::ATA_COMMAND;
use cellgov_ps3_abi::lv1::ppe::game_os_logical_ppe_id;
use cellgov_ps3_abi::lv1::status::{zero_extended, LV1_SUCCESS};
use cellgov_ps3_abi::lv1::storage_command::FLUSH_COMMAND;
use cellgov_ps3_abi::lv1::storage_device_read::{
    device_read_check, kernel_reads_through_device_0, DeviceTransferCheck,
    DEVICE_COMPLETION_STATUS, DEVICE_READ_ALL_REGIONS_FLAG, DEVICE_READ_NULL_BUFFER_STATUS,
    DEVICE_READ_THROUGH_DEVICE_0_FLAG, DEVICE_REQUEST_TAGS_FULL_STATUS, DISK_DEVICE_ID,
    FLASH_DEVICE_ID, FLASH_REQUEST_TAG_BIT,
};
use cellgov_ps3_abi::lv1::storage_read::{
    STORAGE_READ_NOT_READY_STATUS, STORAGE_READ_NO_DEVICE_STATUS,
};
use cellgov_ps3_abi::lv1::storage_region_acl::{region_access_lists, DeviceAccess};
use cellgov_ps3_abi::lv1::storage_registration::{registration, StorageDevice, STORAGE_BUS_ID};
use cellgov_time::{usec_to_ticks, GuestTicks};

use super::disk;
use super::registration::{StorageChange, StorageRequest, StorageRequestKind, StorageState};
use super::write::{buffer_real, lv1_answer, BufferPlace, NotifyState};
use super::written_sectors::SectorPlace;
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
use crate::sector_source::{MissingSectors, SectorSource, SectorSources};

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

/// The checks of a transfer: the device, its access lists, the region, the
/// first sector, the sector count and the flags.
type TransferCheck = fn(&StorageDevice, &DeviceAccess, u64, u64, u64, u64) -> DeviceTransferCheck;

/// What sets `storage_read` and `storage_write` of a storage device apart.
pub(super) struct Transfer {
    /// What the disk does for the request.
    pub kind: StorageRequestKind,
    /// The checks of lv1's method, in its order.
    pub check: TransferCheck,
    /// The flag bits with which lv1 counts each region of its list, the
    /// hidden ones too. The model refuses a call with one of them.
    pub all_regions_flags: u64,
    /// The flag bits that the model covers.
    pub flags: u64,
    /// The flag bits that lv1 sets in each request.
    pub set_flags: u64,
    /// The refusals of the calls that the model does not cover.
    pub refusals: TransferRefusals,
}

/// The refusals of a transfer that the model does not cover.
pub(super) struct TransferRefusals {
    /// The call at a firmware whose bus table or region access entries no
    /// source gives.
    pub table: UnmodelledError,
    /// The call for an open device other than the disk and the flash device.
    pub device: UnmodelledError,
    /// The call whose flags count each region of lv1's list.
    pub all_regions: UnmodelledError,
    /// The call that passes lv1's checks with a flag bit that the model does
    /// not cover.
    pub flags: UnmodelledError,
    /// The call whose buffer CellGov holds no storage for.
    pub buffer: UnmodelledError,
    /// The call whose buffer ends past the memory region of its first byte.
    pub buffer_past_region: UnmodelledError,
    /// The call whose buffer no one DMA mapping of the disk or the flash
    /// device holds in full.
    pub unmapped_buffer: UnmodelledError,
}

/// `storage_read` of a storage device.
pub(super) const READ: Transfer = Transfer {
    kind: StorageRequestKind::Read,
    check: device_read_check,
    all_regions_flags: DEVICE_READ_ALL_REGIONS_FLAG,
    flags: DEVICE_READ_THROUGH_DEVICE_0_FLAG,
    set_flags: 0,
    refusals: TransferRefusals {
        table: UNSOURCED_TABLE,
        device: DEVICE_METHOD,
        all_regions: ALL_REGIONS,
        flags: FLAGS,
        buffer: BUFFER,
        buffer_past_region: BUFFER_PAST_REGION,
        unmapped_buffer: UNMAPPED_BUFFER,
    },
};

/// The answer of the call of `transfer` for the storage device r3, which is
/// at most [`STORAGE_DEVICE_ID_MAX`](cellgov_ps3_abi::lv1::storage::STORAGE_DEVICE_ID_MAX).
///
/// A call that fails one of lv1's checks gets lv1's own r3, zero-extended:
/// 1. a device that the bus table does not hold gets
///    [`STORAGE_READ_NO_DEVICE_STATUS`];
/// 2. a device that the partition did not open gets
///    [`STORAGE_READ_NOT_READY_STATUS`];
/// 3. a region, a range or flags that lv1's method refuses get the status of
///    [`Transfer::check`];
/// 4. a call while requests hold every tag of the disk gets
///    [`DEVICE_REQUEST_TAGS_FULL_STATUS`];
/// 5. a buffer at address 0 gets [`DEVICE_READ_NULL_BUFFER_STATUS`], with
///    the freed tag in r4.
///
/// A call that passes these checks gets 0 in r3 and the lowest free tag in
/// r4. The model refuses a call that it does not cover. The disk serves the
/// requests one at a time, in the order of the calls, and each takes
/// [`REQUEST_TIME`]. A request of no sectors completes in the call.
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
pub(super) fn device_transfer(
    transfer: &Transfer,
    request: &HypercallRequest,
    firmware: Option<&str>,
    state: &NotifyState<'_>,
) -> HypercallDisposition {
    let refusals = &transfer.refusals;
    let tables = firmware
        .and_then(registration)
        .zip(firmware.and_then(region_access_lists));
    let Some((table, lists)) = tables else {
        return refusals.table.refusal(request);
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
        return refusals.device.refusal(request);
    };
    let [region, start, count, flags, buffer] = [4, 5, 6, 7, 8].map(|r| request.r(r));
    if flags & transfer.all_regions_flags != 0 {
        return refusals.all_regions.refusal(request);
    }
    match (transfer.check)(device, access, region, start, count, flags) {
        DeviceTransferCheck::Refused(status) => return lv1_answer(status),
        DeviceTransferCheck::Accepted => {}
    }
    if flags & !transfer.flags != 0 {
        return refusals.flags.refusal(request);
    }
    let Some(tag) = state.requests.free_disk_tag() else {
        return lv1_answer(DEVICE_REQUEST_TAGS_FULL_STATUS);
    };
    // The check kept the count inside the region, so the product fits.
    let bytes = count * device.blk_size;
    let rm_size = firmware.and_then(real_mode_size);
    let real = match buffer_real(state.regions, rm_size, buffer, bytes) {
        // lv1 checks no buffer for a request of no sectors.
        _ if count == 0 => 0,
        BufferPlace::Real(real) if state.memory.holds(real, bytes) => real,
        BufferPlace::Real(_) | BufferPlace::Unheld => return refusals.buffer.refusal(request),
        BufferPlace::Lv1(_) => return refusals.buffer_past_region.refusal(request),
    };
    if buffer == 0 {
        return null_buffer_answer(id, tag);
    }
    let mut held = StorageRequest {
        kind: transfer.kind,
        device: id,
        tag,
        region,
        start,
        count,
        flags: flags | transfer.set_flags,
        buffer: real,
        due: request.tick,
        completion: None,
        caller: request.unit,
        pc: request.pc,
    };
    let mut answer = HypercallAnswer::lv1_status(zero_extended(LV1_SUCCESS), [u64::from(tag)]);
    if count == 0 {
        return completed_in_call(request, state, held, answer);
    }
    if !disk_mapped(state.devices, buffer, bytes) {
        return refusals.unmapped_buffer.refusal(request);
    }
    held.due = request_due(state.requests, request.tick);
    answer.push_change(StorageChange::DeviceRequested(held));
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

/// The answer for a transfer with a buffer at address 0: lv1's status, with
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

/// The answer for `held`, a request of no sectors, which the disk completes
/// in the call. `answer` is the call's answer so far.
fn completed_in_call(
    request: &HypercallRequest,
    state: &NotifyState<'_>,
    mut held: StorageRequest,
    mut answer: HypercallAnswer,
) -> HypercallDisposition {
    held.completion = Some(DEVICE_COMPLETION_STATUS);
    answer.push_change(StorageChange::DeviceRequested(held));
    if let Some(port) = state.devices.storage_device_port(held.device) {
        if let Err(error) = raise::event(request.into(), &state.raise, port.port, &mut answer) {
            return error.refusal(request);
        }
    }
    HypercallDisposition::Answered(answer)
}

/// Whether one DMA mapping of the disk or the flash device holds all of the
/// `bytes` bytes at `buffer`.
pub(super) fn disk_mapped(devices: &DeviceBusState, buffer: u64, bytes: u64) -> bool {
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
        let command = |command| HypercallRefusal::StorageCommand {
            unit: self.caller,
            pc: self.pc,
            device: self.device,
            command,
            what,
        };
        let number = match self.kind {
            StorageRequestKind::Read => STORAGE_READ,
            StorageRequestKind::Write => STORAGE_WRITE,
            StorageRequestKind::Flush => return command(FLUSH_COMMAND),
            StorageRequestKind::Ata { .. } => return command(ATA_COMMAND),
        };
        HypercallRefusal::UnmodelledInput {
            number,
            unit: self.caller,
            pc: self.pc,
            what,
        }
    }

    /// The place of each sector of the request, ascending.
    pub(super) fn places(self) -> impl Iterator<Item = SectorPlace> {
        (0..self.count).map(move |offset| SectorPlace {
            device: self.device,
            region: self.region,
            // The call kept the sectors inside the region.
            sector: self.start + offset,
        })
    }
}

/// The source of the region of the transfer `held`, and the bytes in one
/// sector of its device.
///
/// # Errors
///
/// Returns a [`MissingSectors`] in these cases:
/// - no source of `sources` holds the region;
/// - [`DEVICE_READ_THROUGH_DEVICE_0_FLAG`] is not in `held` as the kernel
///   has it for the device; see [`kernel_reads_through_device_0`].
pub(super) fn region_source<'a>(
    held: &StorageRequest,
    firmware: Option<&str>,
    sources: &'a SectorSources,
) -> Result<(&'a dyn SectorSource, usize), MissingSectors> {
    let (device, region) = (held.device, held.region);
    let sector_bytes = firmware
        .and_then(registration)
        .and_then(|table| table.device(device))
        .and_then(|table| usize::try_from(table.blk_size).ok());
    let found = sources
        .get(device, region)
        .zip(sector_bytes)
        .ok_or(MissingSectors::NoSource { device, region })?;
    let through_device_0 = held.flags & DEVICE_READ_THROUGH_DEVICE_0_FLAG != 0;
    match (kernel_reads_through_device_0(device), through_device_0) {
        (true, false) => Err(MissingSectors::FlagClear { device, region }),
        (false, true) => Err(MissingSectors::FlagSet { device, region }),
        _ => Ok(found),
    }
}

/// The bytes that the disk transfers for `read`.
///
/// They come from the source of the request's region. Each sector that
/// `storage` holds as written replaces the source's sector.
///
/// # Errors
///
/// Returns a [`MissingSectors`] in these cases:
/// - [`region_source`] gives no source;
/// - the source gives no bytes, also when the partition wrote each sector.
pub(crate) fn transfer(
    read: StorageRequest,
    firmware: Option<&str>,
    sources: &SectorSources,
    storage: &StorageState,
) -> Result<Vec<u8>, MissingSectors> {
    let (source, sector_bytes) = region_source(&read, firmware, sources)?;
    // The buffer of the call held the bytes, so the length fits.
    let mut bytes = vec![0; read.count as usize * sector_bytes];
    source
        .read(read.start, &mut bytes)
        .map_err(|source| MissingSectors::Source {
            device: read.device,
            region: read.region,
            source,
        })?;
    for (place, sector) in read.places().zip(bytes.chunks_exact_mut(sector_bytes)) {
        if let Some(written) = storage.written_sector(place) {
            sector.copy_from_slice(written);
        }
    }
    Ok(bytes)
}

/// The disk's write of `bytes`, the data of the request `read`, to the
/// buffer.
///
/// # Errors
///
/// Returns the [`StorageRequest::refusal`] of `read` when a register file of
/// `memory` cannot settle the write.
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
/// A flush and an ATA command have a callback of their own, which gives the
/// status to the same completion function
/// [OFW-4.93 lv1 a:0x26FB18-0x26FB5C].
///
/// lv1 then starts the request behind `read`
/// [OFW-4.93 lv1 a:0x26FB5C-0x26FCF0] [OFW-4.93 lv1 a:0x270B50-0x270DEC].
///
/// # Errors
///
/// Returns a [`StorageRequest::refusal`]:
/// - that of `read` for each error of [`device_event`];
/// - that of the request behind it for each error of its start.
pub(crate) fn completion_entry(
    event: &StorageCompletion,
    read: StorageRequest,
    input: &CompletionInput<'_>,
) -> Result<(DeviceInterruptAnswer, Vec<StateChange>), HypercallRefusal> {
    let completed = StorageChange::DeviceRequested(StorageRequest {
        completion: Some(DEVICE_COMPLETION_STATUS),
        ..read
    });
    let (answer, changes) = device_event(event, read.device, completed, input)
        .map_err(|error| read.refusal(error.what))?;
    if let Some(next) = input.groups.storage().disk_request_behind(&read) {
        let devices = input.groups.device_bus();
        disk::start_behind(&next, &answer.effects, devices, input.memory)
            .map_err(|error| next.refusal(error.what))?;
    }
    Ok((answer, changes))
}

/// The state that lv1's completion of a storage request reads.
pub(crate) struct CompletionInput<'a> {
    /// The firmware version that the hypervisor answers for.
    pub firmware: Option<&'a str>,
    /// The state of each hypercall group.
    pub groups: &'a GroupStates,
    /// The memory that holds the bitmaps and what the device wrote.
    pub memory: &'a GuestMemory,
    /// The saved MSR of each thread.
    pub msrs: &'a SavedMsrs,
    /// The registers of each running or paused thread.
    pub running: &'a RunningThreads,
}

/// lv1's completion of a request of the storage device `device`, where
/// `completed` gives the request its status.
///
/// The changes are `completed` and lv1's event on the port that the
/// partition connected to the device, when it connected one.
///
/// # Errors
///
/// Returns the case that the model does not cover:
/// - lv1's event, or the return of a woken or signalled thread;
/// - event writes that a register file of the memory cannot settle.
pub(super) fn device_event(
    event: &StorageCompletion,
    device: u64,
    completed: StorageChange,
    input: &CompletionInput<'_>,
) -> Result<(DeviceInterruptAnswer, Vec<StateChange>), UnmodelledError> {
    let &CompletionInput {
        firmware,
        groups,
        memory,
        msrs,
        running,
    } = input;
    // The r3 and the return path of this answer reach no thread.
    let mut answer = HypercallAnswer::lv1_status(zero_extended(LV1_SUCCESS), []);
    answer.push_change(completed);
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
    if let Some(port) = groups.device_bus().storage_device_port(device) {
        raise::event(origin, &state, port.port, &mut answer)?;
    }
    let ppe_id = firmware.and_then(game_os_logical_ppe_id);
    let (resumed, interrupted) =
        wake_returns(ppe_id, groups, memory, msrs, running, &answer.changes)?;
    let writes: Vec<ByteRange> = answer
        .effects
        .iter()
        .filter_map(|effect| match effect {
            Effect::SharedWriteIntent { range, .. } => Some(*range),
            _ => None,
        })
        .collect();
    if memory.unsettled_by(&writes, &[]).is_some() {
        return Err(UNSETTLED);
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
