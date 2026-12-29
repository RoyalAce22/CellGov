//! The ATA commands that `storage_send_device_command` sends to the disk,
//! storage device 3.
//!
//! CellGov declares the disk. It is not the console's disk. The model covers
//! one ATA command, IDENTIFY DEVICE, whose answer is
//! [`declared_identification`].
//!
//! The disk holds a command in one ring with its reads, its writes and its
//! flushes, and serves them in the order of the calls. lv1 reads the command
//! block when it starts the command.
//!
//! Facts: `topic:lv1.storage.disk_command`, `lv1.storage.flash_command.shared_ring`.

use cellgov_effects::Effect;
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory};
use cellgov_ps3_abi::lv1::disk_command::{
    declared_identification, AtaBlock, ATA_BLOCK_BYTES, IDENTIFICATION_BYTES, IDENTIFY_DEVICE,
};
use cellgov_ps3_abi::lv1::storage_device_read::DISK_DEVICE_ID;
use cellgov_ps3_abi::lv1::storage_registration::registration;

use super::command::UNSOURCED_TABLE;
use super::device_read::disk_mapped;
use super::drive::{writes_reach, COMMAND_BUFFER};
use super::registration::{StorageRequest, StorageRequestKind};
use crate::answer::{HypercallRefusal, UnmodelledError};
use crate::group::device_bus::DeviceBusState;

/// The command whose command length is below [`ATA_BLOCK_BYTES`].
///
/// lv1 completes a command with a length below 32 with an error. It copies
/// 40 bytes for each other length.
///
/// Facts: `lv1.storage.disk_command.block_length`, `lv1.storage.disk_command.block_copy`.
pub(super) const SHORT_BLOCK: UnmodelledError =
    UnmodelledError::new("an ATA command to the disk whose command block is shorter than 40 bytes");

/// The command whose data buffer does not hold an identification.
///
/// lv1 does not compare the data length with the number of bytes that the
/// block names. A length of 0 also starts the command.
///
/// Facts: `lv1.storage.disk_command.data_check`.
pub(super) const SHORT_DATA: UnmodelledError =
    UnmodelledError::new("an ATA command to the disk whose data buffer is shorter than 512 bytes");

/// The ATA command other than IDENTIFY DEVICE.
const OTHER_ATA_COMMAND: UnmodelledError =
    UnmodelledError::new("an ATA command to the disk other than IDENTIFY DEVICE");

/// The IDENTIFY DEVICE whose block names another transfer. No source gives
/// the end of such a command.
const TRANSFER: UnmodelledError = UnmodelledError::new(
    "an IDENTIFY DEVICE to the disk whose block does not name a read of 512 bytes by programmed I/O",
);

/// The IDENTIFY DEVICE whose data no DMA mapping holds in full. lv1
/// completes the command with an error when its lookup of the data fails.
///
/// Facts: `lv1.storage.disk_command.mapping`.
const UNMAPPED_DATA: UnmodelledError = UnmodelledError::new(
    "an IDENTIFY DEVICE to the disk whose data buffer no DMA mapping of the disk holds in full",
);

/// The queued command whose block lv1's event changes.
///
/// lv1 gives the event of the request before it, and then copies the block.
/// The model reads the block without the writes of the event.
///
/// Facts: `lv1.storage.disk_command.next_after_command`,
/// `lv1.storage.disk_command.next_after_transfer`.
const EVENT_IN_BLOCK: UnmodelledError = UnmodelledError::new(
    "a queued ATA command whose block the event of the request before it writes",
);

/// The checks of lv1's start of `held`. A request of another kind than
/// [`StorageRequestKind::Ata`] has none. `memory` holds the command block.
///
/// # Errors
///
/// Returns the case that the model does not cover:
/// - the block has no storage in `memory`;
/// - the block names another command or another transfer than the read of
///   the identification;
/// - no mapping of `devices` holds the data.
pub(super) fn start(
    held: &StorageRequest,
    devices: &DeviceBusState,
    memory: &GuestMemory,
) -> Result<(), UnmodelledError> {
    let StorageRequestKind::Ata {
        block,
        data_address,
    } = held.kind
    else {
        return Ok(());
    };
    let block = block_range(block)
        .and_then(|range| memory.read(range))
        .and_then(|bytes| <[u8; ATA_BLOCK_BYTES]>::try_from(bytes.as_ref()).ok())
        .ok_or(COMMAND_BUFFER)?;
    let ata = AtaBlock::read(&block);
    if ata.command != IDENTIFY_DEVICE {
        return Err(OTHER_ATA_COMMAND);
    }
    if !ata.reads_identification() {
        return Err(TRANSFER);
    }
    if !disk_mapped(devices, data_address, IDENTIFICATION_BYTES as u64) {
        return Err(UNMAPPED_DATA);
    }
    Ok(())
}

/// [`start`] of `next`, the request behind one that completes. `writes` are
/// the writes of the event of that one, which `memory` does not hold.
///
/// # Errors
///
/// Returns the case that the model does not cover:
/// - one of `writes` changes the command block;
/// - each case of [`start`].
pub(super) fn start_behind(
    next: &StorageRequest,
    writes: &[Effect],
    devices: &DeviceBusState,
    memory: &GuestMemory,
) -> Result<(), UnmodelledError> {
    if let StorageRequestKind::Ata { block, .. } = next.kind {
        if block_range(block).is_some_and(|range| writes_reach(writes, range)) {
            return Err(EVENT_IN_BLOCK);
        }
    }
    start(next, devices, memory)
}

fn block_range(block: u64) -> Option<ByteRange> {
    ByteRange::new(GuestAddr::new(block), ATA_BLOCK_BYTES as u64)
}

/// The data that the disk transfers for `held`, a request of the kind
/// [`StorageRequestKind::Ata`] that [`start`] let through.
///
/// # Errors
///
/// Returns the refusal of `held` at a firmware whose bus table no source
/// gives.
pub(crate) fn identification(
    held: &StorageRequest,
    firmware: Option<&str>,
) -> Result<Vec<u8>, HypercallRefusal> {
    firmware
        .and_then(registration)
        .and_then(|table| table.device(DISK_DEVICE_ID))
        .map(|disk| declared_identification(disk.n_blocks).to_vec())
        .ok_or_else(|| held.refusal(UNSOURCED_TABLE.what))
}
