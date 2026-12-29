//! The Blu-ray drive, storage device 2: the start and the completion of the
//! commands that `storage_send_device_command` sends it.
//!
//! CellGov declares the drive. It is not the console's drive:
//! - It holds no disc, its tray is closed, and neither changes. So lv1 gets
//!   no media interrupt.
//! - It has no authentication function, and it obeys the MMC-6 and SPC-3
//!   standards. So it refuses a REPORT KEY packet of a reserved key class.
//! - It has no unit attention to report.
//!
//! Facts: `topic:lv1.storage.declared_drive`, `topic:lv1.storage.packet_command`,
//! `topic:lv1.storage.controller_query`, `topic:lv1.storage.command_dispatcher`.

use cellgov_effects::{Effect, WritePayload};
use cellgov_event::UnitId;
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory};
use cellgov_ps3_abi::lv1::storage_command::{
    CONTROLLER_QUERY_COMMAND, CONTROLLER_QUERY_DATA_BYTES,
};
use cellgov_ps3_abi::lv1::storage_device_read::DEVICE_COMPLETION_STATUS;
use cellgov_ps3_abi::lv1::storage_packet::{
    PacketBlock, DECLARED_QUERY_REPLY, INVALID_PACKET_FIELD_COMPLETION, PACKET_BLOCK_BYTES,
    PACKET_BYTES, PACKET_COMMAND, REPORT_KEY, VENDOR_KEY_CLASS,
};
use cellgov_ps3_abi::lv1::storage_registration::STORAGE_BUS_ID;
use cellgov_time::{usec_to_ticks, GuestTicks};

use super::device_read::{device_event, CompletionInput, StorageCompletion};
use super::registration::{DeviceCommand, StorageChange, StorageState};
use crate::answer::{HypercallRefusal, UnmodelledError};
use crate::device_interrupt::DeviceInterruptAnswer;
use crate::group::device_bus::{DeviceBusState, OpenDevice};
use crate::group::state::StateChange;

/// The guest time that the drive takes for one command.
///
/// No source gives the time of a command on the console. CellGov chose this
/// value. It is longer than the caller's own work after the call, so the
/// caller records the tag before the event comes.
pub(super) const COMMAND_TIME: GuestTicks = GuestTicks::new(usec_to_ticks(100));

/// A command whose data buffer CellGov holds no storage for.
pub(super) const DATA_BUFFER: UnmodelledError = UnmodelledError::new(
    "a storage_send_device_command whose data buffer CellGov holds no storage for",
);

/// A command whose command buffer CellGov holds no storage for.
pub(super) const COMMAND_BUFFER: UnmodelledError = UnmodelledError::new(
    "a storage_send_device_command whose command buffer CellGov holds no storage for",
);

/// A command id to the drive other than the controller query and the packet
/// command, or one to the disk other than the ATA command.
///
/// The dispatcher of the drive asks lv1's policy, and starts the command
/// through its own case of the table at 0x2721B8
/// [OFW-4.93 lv1 a:0x272198-0x2721B4]. No read covers those cases in full,
/// nor the other cases of the disk.
///
/// The command 30h can make lv1 complete a failed packet without its sense
/// data. The status of a refused packet in this model holds only while no
/// command 30h runs.
///
/// Facts: `topic:lv1.storage.packet_command`.
pub(super) const OTHER_COMMAND: UnmodelledError =
    UnmodelledError::new("a storage_send_device_command of a command id whose case is not read");

/// The controller query whose data buffer is short.
///
/// lv1 completes the request when it starts the command
/// [OFW-4.93 lv1 a:0x27227C-0x2722A8].
pub(super) const SHORT_DATA: UnmodelledError =
    UnmodelledError::new("a controller query whose data buffer is short");

/// The packet command that lv1 completes with an error when it starts the
/// command: its block is short, or it names no packet.
///
/// Facts: `topic:lv1.storage.packet_command`.
const SHORT_PACKET: UnmodelledError = UnmodelledError::new(
    "a packet command to the Blu-ray drive whose block is short or names no packet",
);

/// The packet command whose block names no transfer of data, or a protocol
/// that lv1 gives no type of its own [OFW-4.93 lv1 a:0x261644-0x261684].
const NO_TRANSFER: UnmodelledError = UnmodelledError::new(
    "a packet command to the Blu-ray drive whose protocol is not programmed I/O or DMA",
);

/// The packet command whose data buffer ends past a DMA mapping that holds
/// its first byte, or whose first byte no mapping holds.
///
/// lv1 also accepts a buffer that adjacent mappings hold together. With no
/// mapping of its first byte, lv1 completes the command with an error.
///
/// Facts: `topic:lv1.storage.packet_command`.
const UNMAPPED_DATA: UnmodelledError = UnmodelledError::new(
    "a packet command to the Blu-ray drive whose data buffer the DMA mapping of its first byte does not hold in full",
);

/// The packet that does not reach the drive as one whole packet: lv1 sends
/// the length that the block names. A shorter packet can lose its key class.
///
/// No source gives the answer of a drive to such a packet.
const PACKET_LENGTH: UnmodelledError =
    UnmodelledError::new("a packet to the Blu-ray drive whose length is not 12 bytes");

/// The DMA packet whose direction is not the one of REPORT KEY.
///
/// The drive gets the direction with the packet, and no source gives its
/// answer when the two differ.
const DMA_DIRECTION: UnmodelledError =
    UnmodelledError::new("a DMA packet to the Blu-ray drive whose direction is not from the drive");

/// The queued packet command whose block lv1's event changes.
///
/// lv1 gives the event of the command before it, and then copies the block
/// [OFW-4.93 lv1 a:0x27309C-0x2730D8]. The model reads the block without
/// the writes of the event.
const EVENT_IN_BLOCK: UnmodelledError = UnmodelledError::new(
    "a queued packet command whose block the event of the command before it writes",
);

/// The packet whose answer from the declared drive no standard settles.
const PACKET: UnmodelledError = UnmodelledError::new(
    "a packet to the Blu-ray drive other than REPORT KEY with the key class E0h",
);

/// The completion whose memory write reaches a device register file.
const UNSETTLED: UnmodelledError = UnmodelledError::new(
    "the completion of a device command with a memory write that a device register file cannot settle",
);

impl DeviceCommand {
    /// The refusal of this command's start or completion, which names the
    /// call that sent the command.
    pub(super) fn refusal(&self, error: UnmodelledError) -> HypercallRefusal {
        HypercallRefusal::StorageCommand {
            unit: self.caller,
            pc: self.pc,
            device: self.device,
            command: self.command,
            what: error.what,
        }
    }

    /// The write of `words` to the data buffer of this controller query.
    fn words_write(&self, words: [u32; 3], unit: UnitId, tick: GuestTicks) -> Option<Effect> {
        let range = ByteRange::new(GuestAddr::new(self.data), CONTROLLER_QUERY_DATA_BYTES)?;
        Some(Effect::SharedWriteIntent {
            range,
            bytes: WritePayload::new(words.iter().flat_map(|word| word.to_be_bytes()).collect()),
            source: unit,
            source_time: tick,
        })
    }

    /// Whether each DMA mapping that holds the first byte of this command's
    /// data buffer holds all of its `bytes` bytes, and there is one.
    ///
    /// lv1 takes one mapping of the first byte, and fails when that mapping
    /// and those adjacent to it are too short
    /// [OFW-4.93 lv1 a:0x225B30-0x225B60] [OFW-4.93 lv1 a:0x26A3F0-0x26A3FC].
    /// The model does not know which one lv1 takes, so each one must do.
    fn data_mapped(&self, devices: &DeviceBusState, bytes: u64) -> bool {
        let drive = OpenDevice {
            bus: STORAGE_BUS_ID,
            device: self.device,
        };
        devices
            .mappings_of(drive)
            .filter_map(|mapping| {
                let offset = self.data_address.checked_sub(mapping.lpar_address)?;
                mapping.length.checked_sub(offset).filter(|&left| left > 0)
            })
            .min()
            .is_some_and(|shortest| bytes <= shortest)
    }

    /// Whether one of `writes` changes the packet block of this command.
    fn block_changes(&self, writes: &[Effect]) -> bool {
        let bytes = self.block_bytes.min(PACKET_BLOCK_BYTES as u64);
        // The start refuses a block that wraps, because no memory holds it.
        let Some(block) = ByteRange::new(GuestAddr::new(self.block), bytes) else {
            return false;
        };
        self.command == PACKET_COMMAND && writes_reach(writes, block)
    }

    /// The status with which lv1 completes this command.
    fn drive_status(&self) -> u64 {
        if self.command == PACKET_COMMAND {
            INVALID_PACKET_FIELD_COMPLETION
        } else {
            DEVICE_COMPLETION_STATUS
        }
    }
}

/// Whether one of `writes` changes a byte of `block`.
pub(super) fn writes_reach(writes: &[Effect], block: ByteRange) -> bool {
    writes.iter().any(|write| match write {
        Effect::SharedWriteIntent { range, .. } => range.overlaps(block),
        _ => false,
    })
}

/// The guest time at which the drive completes a command that it takes at
/// `tick`, after each command of `commands` that waits.
pub(super) fn command_due(commands: &StorageState, tick: GuestTicks) -> GuestTicks {
    let started = commands
        .last_command_completion()
        .map_or(tick, |last| last.max(tick));
    started.saturating_add(COMMAND_TIME)
}

/// lv1's start of `command` at `tick`, with the memory write that it makes.
/// `unit` is the unit that the write carries.
///
/// The start of a controller query writes 0 to its three words. The start
/// of a packet command writes nothing.
///
/// # Errors
///
/// Returns the case that the model does not cover:
/// - a buffer has no storage in `memory`, or is short;
/// - a mapping of `devices` for the data of a packet is short, or there is
///   none;
/// - the packet is one whose answer CellGov does not declare;
/// - the command is another one.
pub(super) fn start(
    command: &DeviceCommand,
    devices: &DeviceBusState,
    memory: &GuestMemory,
    unit: UnitId,
    tick: GuestTicks,
) -> Result<Option<Effect>, UnmodelledError> {
    match command.command {
        CONTROLLER_QUERY_COMMAND => {
            if command.data_bytes < CONTROLLER_QUERY_DATA_BYTES {
                return Err(SHORT_DATA);
            }
            if !memory.holds(command.data, CONTROLLER_QUERY_DATA_BYTES) {
                return Err(DATA_BUFFER);
            }
            Ok(command.words_write([0; 3], unit, tick))
        }
        PACKET_COMMAND => packet_start(command, devices, memory).map(|()| None),
        _ => Err(OTHER_COMMAND),
    }
}

/// The checks of the start of a packet command. lv1 reads the packet block
/// here, so a queued command sends the bytes that `memory` holds at its
/// start [OFW-4.93 lv1 a:0x272340-0x272548].
fn packet_start(
    command: &DeviceCommand,
    devices: &DeviceBusState,
    memory: &GuestMemory,
) -> Result<(), UnmodelledError> {
    let block_bytes = PACKET_BLOCK_BYTES as u64;
    if command.block_bytes < block_bytes {
        return Err(SHORT_PACKET);
    }
    let block = ByteRange::new(GuestAddr::new(command.block), block_bytes)
        .and_then(|range| memory.read(range))
        .and_then(|bytes| <[u8; PACKET_BLOCK_BYTES]>::try_from(bytes.as_ref()).ok())
        .ok_or(COMMAND_BUFFER)?;
    let packet = PacketBlock::read(&block);
    if packet.packet_bytes == 0 {
        return Err(SHORT_PACKET);
    }
    if !packet.transfers_data() {
        return Err(NO_TRANSFER);
    }
    // lv1 looks for the first byte also when the packet transfers none.
    let bytes = u64::from(packet.transfer_bytes).max(1);
    if !command.data_mapped(devices, bytes) {
        return Err(UNMAPPED_DATA);
    }
    if packet.packet_bytes != PACKET_BYTES {
        return Err(PACKET_LENGTH);
    }
    if packet.is_dma_not_from_drive() {
        return Err(DMA_DIRECTION);
    }
    if packet.operation != REPORT_KEY || packet.key_class != VENDOR_KEY_CLASS {
        return Err(PACKET);
    }
    Ok(())
}

/// The words that lv1 writes for the reply of the drive to `command`, or
/// `None` for a packet, which the declared drive refuses with no data.
///
/// # Errors
///
/// Returns the command's [`HypercallRefusal::StorageCommand`] when a
/// register file of `memory` cannot settle the write.
pub(crate) fn reply_write(
    event: &StorageCompletion,
    command: &DeviceCommand,
    memory: &GuestMemory,
) -> Result<Option<Effect>, HypercallRefusal> {
    if command.command != CONTROLLER_QUERY_COMMAND {
        return Ok(None);
    }
    let write = command.words_write(DECLARED_QUERY_REPLY, event.unit, event.tick);
    settled(write, memory).map_err(|error| command.refusal(error))
}

/// `write`, when each register file of `memory` can settle it.
fn settled(write: Option<Effect>, memory: &GuestMemory) -> Result<Option<Effect>, UnmodelledError> {
    if let Some(Effect::SharedWriteIntent { range, .. }) = &write {
        if memory.unsettled_by(&[*range], &[]).is_some() {
            return Err(UNSETTLED);
        }
    }
    Ok(write)
}

/// What lv1 does after the drive's work on `command`, with the group
/// changes that the hypervisor applies. `input` holds the memory with the
/// words of [`reply_write`].
///
/// lv1 completes the command, gives the event of the drive's port, and then
/// starts the next command of its ring
/// [OFW-4.93 lv1 a:0x27309C-0x2730D8].
///
/// # Errors
///
/// Returns a [`HypercallRefusal::StorageCommand`] in these cases:
/// - the model does not cover the event of `command`, and the refusal names
///   `command`;
/// - the model does not cover the start of the next command, and the refusal
///   names that one.
pub(crate) fn command_completion(
    event: &StorageCompletion,
    command: &DeviceCommand,
    input: &CompletionInput<'_>,
) -> Result<(DeviceInterruptAnswer, Vec<StateChange>), HypercallRefusal> {
    let completed = StorageChange::DeviceCommandStarted(DeviceCommand {
        completion: Some(command.drive_status()),
        ..*command
    });
    let (mut answer, changes) = device_event(event, command.device, completed, input)
        .map_err(|error| command.refusal(error))?;
    if let Some(next) = input.groups.storage().command_behind(command) {
        if next.block_changes(&answer.effects) {
            return Err(next.refusal(EVENT_IN_BLOCK));
        }
        let devices = input.groups.device_bus();
        let write = start(&next, devices, input.memory, event.unit, event.tick)
            .and_then(|write| settled(write, input.memory))
            .map_err(|error| next.refusal(error))?;
        answer.effects.extend(write);
    }
    Ok((answer, changes))
}

#[cfg(test)]
#[path = "tests/drive_tests.rs"]
mod tests;
