//! The DMA mappings that hold the buffers of the storage devices' transfers.
//!
//! lv1 looks for the mapping of a buffer when it starts the transfer. The
//! transfer then uses the bus address, and holds no count of the mapping. So
//! the partition can unmap the buffer of a request that waits.
//!
//! Facts: `topic:lv1.storage.transfer_mapping`.

use cellgov_ps3_abi::lv1::disk_command::IDENTIFICATION_BYTES;
use cellgov_ps3_abi::lv1::storage_device_read::{DISK_DEVICE_ID, FLASH_DEVICE_ID};
use cellgov_ps3_abi::lv1::storage_registration::{registration, STORAGE_BUS_ID};

use super::registration::{StorageRequest, StorageRequestKind};
use super::write::{buffer_real, BufferPlace};
use crate::group::device_bus::{DeviceBusState, DmaMapping, OpenDevice};
use crate::group::memory::region::{real_mode_size, MemoryState};
use crate::group::state::GroupStates;

/// The bytes that `mapping` holds from `address` on, or `None` when it does
/// not hold the byte there.
fn bytes_from(mapping: &DmaMapping, address: u64) -> Option<u64> {
    let offset = address.checked_sub(mapping.lpar_address)?;
    mapping.length.checked_sub(offset).filter(|&left| left > 0)
}

/// Whether each mapping of `mappings` that holds the byte at `address` holds
/// all of the `bytes` bytes there, and there is one.
///
/// lv1 takes one mapping of the first byte, and fails when that mapping and
/// those adjacent to it are too short
/// [OFW-4.93 lv1 a:0x225B30-0x225B60] [OFW-4.93 lv1 a:0x26A3F0-0x26A3FC].
/// The model does not know which one lv1 takes, so each of them must hold
/// the bytes.
pub(super) fn held_in_full(
    mappings: impl Iterator<Item = DmaMapping>,
    address: u64,
    bytes: u64,
) -> bool {
    mappings
        .filter_map(|mapping| bytes_from(&mapping, address))
        .min()
        .is_some_and(|shortest| bytes <= shortest)
}

/// Whether the DMA mappings of the disk and the flash device hold the `bytes`
/// bytes at `buffer`, by the rule of [`held_in_full`].
pub(super) fn disk_mapped(devices: &DeviceBusState, buffer: u64, bytes: u64) -> bool {
    held_in_full(disk_mappings(devices), buffer, bytes)
}

/// The DMA mappings of the disk and the flash device.
///
/// Both devices give lv1 the DMA device of the disk's controller, so a
/// mapping for one of them serves the other
/// [OFW-4.93 lv1 a:0x25D640-0x25D668] [OFW-4.93 lv1 a:0x26D9D8-0x26D9E4].
fn disk_mappings(devices: &DeviceBusState) -> impl Iterator<Item = DmaMapping> + '_ {
    [DISK_DEVICE_ID, FLASH_DEVICE_ID]
        .into_iter()
        .flat_map(|device| {
            devices.mappings_of(OpenDevice {
                bus: STORAGE_BUS_ID,
                device,
            })
        })
}

/// Whether an unmap of `mapping` takes the buffer of a request that the disk
/// has not completed.
///
/// The request that runs has the bus address of one mapping of its first
/// byte. The model does not know which one, so each of them counts. A request
/// that waits behind it needs its buffer in the mappings that are left.
pub(crate) fn unmap_takes_a_buffer(
    mapping: &DmaMapping,
    firmware: Option<&str>,
    groups: &GroupStates,
) -> bool {
    let devices = groups.device_bus();
    if !disk_mappings(devices).any(|held| held == *mapping) {
        return false;
    }
    let requests = groups.storage();
    let running = requests.next_disk_request().map(|request| request.tag);
    requests
        .disk_requests()
        .filter(|request| request.completion.is_none())
        .any(|request| match request_buffer(&request, firmware, groups) {
            RequestBuffer::Absent => false,
            RequestBuffer::Unplaced => true,
            RequestBuffer::At { address, bytes } => {
                let left = disk_mappings(devices).filter(|held| held != mapping);
                bytes_from(mapping, address).is_some()
                    && (running == Some(request.tag) || !held_in_full(left, address, bytes))
            }
        })
}

/// Whether the DMA mappings hold the buffer of `request` when the disk starts
/// it, by the rule of [`held_in_full`]. A request with no buffer needs none.
pub(super) fn start_finds_buffer(
    request: &StorageRequest,
    firmware: Option<&str>,
    groups: &GroupStates,
) -> bool {
    match request_buffer(request, firmware, groups) {
        RequestBuffer::Absent => true,
        RequestBuffer::Unplaced => false,
        RequestBuffer::At { address, bytes } => disk_mapped(groups.device_bus(), address, bytes),
    }
}

/// The buffer of a request in the partition's memory.
enum RequestBuffer {
    /// The request has no buffer.
    Absent,
    /// No memory region holds the buffer now, or no source gives the sector
    /// size.
    Unplaced,
    /// The buffer has `bytes` bytes at the logical partition address
    /// `address`.
    At { address: u64, bytes: u64 },
}

fn request_buffer(
    request: &StorageRequest,
    firmware: Option<&str>,
    groups: &GroupStates,
) -> RequestBuffer {
    let placed = match request.kind {
        StorageRequestKind::Flush => return RequestBuffer::Absent,
        StorageRequestKind::Ata { data_address, .. } => {
            Some((data_address, IDENTIFICATION_BYTES as u64))
        }
        StorageRequestKind::Read | StorageRequestKind::Write => firmware
            .and_then(registration)
            .and_then(|table| table.device(request.device))
            .and_then(|device| request.count.checked_mul(device.blk_size))
            .zip(lpar_address(
                groups.memory().regions(),
                firmware,
                request.buffer,
            ))
            .map(|(bytes, address)| (address, bytes)),
    };
    placed.map_or(RequestBuffer::Unplaced, |(address, bytes)| {
        RequestBuffer::At { address, bytes }
    })
}

/// The logical partition address of the byte that CellGov stores at the real
/// address `real`, the reverse of [`buffer_real`].
fn lpar_address(regions: &MemoryState, firmware: Option<&str>, real: u64) -> Option<u64> {
    let allocated = regions.regions().iter().find_map(|region| {
        let offset = real.checked_sub(regions.storage_of(region)?)?;
        (offset < region.size).then_some(region.lpar_address + offset)
    });
    let found = allocated.or_else(|| {
        firmware
            .and_then(real_mode_size)
            .is_some_and(|size| real < size)
            .then_some(real)
    });
    debug_assert!(
        found.is_none_or(|address| {
            let rm_size = firmware.and_then(real_mode_size);
            buffer_real(regions, rm_size, address, 1) == BufferPlace::Real(real)
        }),
        "lpar_address is not the reverse of buffer_real at 0x{real:016x}"
    );
    found
}
