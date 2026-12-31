//! A `storage_write` of a storage device from 0 to 6, and the sectors that
//! its completion changes.
//!
//! lv1 gives the request a tag and returns, as for a read. The disk holds a
//! write with its reads and flushes, and serves them one at a time. CellGov
//! keeps the written sectors as state of the run. No host file gets them.
//!
//! Facts: `topic:lv1.storage.device_write`.

use std::sync::Arc;

use cellgov_mem::{ByteRange, GuestAddr, GuestMemory};
use cellgov_ps3_abi::lv1::storage_device_read::DEVICE_READ_THROUGH_DEVICE_0_FLAG;
use cellgov_ps3_abi::lv1::storage_device_write::{
    device_write_check, DEVICE_WRITE_ALL_REGIONS_FLAGS, DEVICE_WRITE_FLAG,
};

use super::device_read::{region_source, Transfer, TransferRefusals};
use super::registration::{StorageChange, StorageRequest, StorageRequestKind};
use crate::answer::UnmodelledError;
use crate::sector_source::{MissingSectors, SectorSources};

/// The call whose buffer CellGov holds no storage for, and the completion
/// whose buffer CellGov cannot read.
const BUFFER: UnmodelledError = UnmodelledError::new(
    "a storage_write to a storage device whose buffer CellGov holds no storage for",
);

/// `storage_write` to a storage device.
pub(super) const WRITE: Transfer = Transfer {
    kind: StorageRequestKind::Write,
    check: device_write_check,
    all_regions_flags: DEVICE_WRITE_ALL_REGIONS_FLAGS,
    flags: DEVICE_READ_THROUGH_DEVICE_0_FLAG | DEVICE_WRITE_FLAG,
    set_flags: DEVICE_WRITE_FLAG,
    refusals: TransferRefusals {
        table: UnmodelledError::new(
            "a storage_write at a firmware whose storage device regions no source gives",
        ),
        device: UnmodelledError::new(
            "a storage_write to a storage device other than the disk and the flash",
        ),
        all_regions: UnmodelledError::new(
            "a storage_write with flag bit 1 or 32, which counts the hidden regions",
        ),
        flags: UnmodelledError::new(
            "a storage_write to a storage device with a flag bit other than bits 2 and 3 set",
        ),
        buffer: BUFFER,
        buffer_past_region: UnmodelledError::new(
            "a storage_write to a storage device whose buffer ends past its memory region",
        ),
        unmapped_buffer: UnmodelledError::new(
            "a storage_write to a storage device whose buffer the DMA mappings of the disk do not hold in full",
        ),
    },
};

/// Why the disk takes no sectors for a write.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum UntakenSectors {
    /// The run has no bytes for the region.
    Missing(MissingSectors),
    /// The memory does not give the bytes of the buffer, for example because
    /// a device owns one of them.
    Buffer(UnmodelledError),
}

/// The changes that give each sector of `write` the bytes that its buffer in
/// `memory` holds.
///
/// lv1 gives the buffer to the controller, which reads it between the call
/// and the completion. No source gives the time of that read. A program that
/// writes a file with `sys_fs_write` cannot see it, because the kernel first
/// copies the bytes of the program to a buffer of its own. CellGov chose the
/// completion, the latest time at which the controller can read the buffer.
///
/// Facts: `topic:lv2.fs.write`, `lv2.fs.write_buffer.block_read`.
///
/// # Errors
///
/// Returns an [`UntakenSectors`] in these cases:
/// - [`region_source`] gives no source, because the sectors around the
///   written ones would have no bytes;
/// - `memory` gives no bytes for the buffer.
pub(crate) fn taken_sectors(
    write: &StorageRequest,
    firmware: Option<&str>,
    sources: &SectorSources,
    memory: &GuestMemory,
) -> Result<Vec<StorageChange>, UntakenSectors> {
    let (_, sector_bytes) =
        region_source(write, firmware, sources).map_err(UntakenSectors::Missing)?;
    let bytes = write
        .count
        .checked_mul(sector_bytes as u64)
        .and_then(|length| ByteRange::new(GuestAddr::new(write.buffer), length))
        .and_then(|range| memory.read(range))
        .ok_or(UntakenSectors::Buffer(BUFFER))?;
    Ok(write
        .places()
        .zip(bytes.chunks_exact(sector_bytes))
        .map(|(place, sector)| StorageChange::SectorWritten(place, Arc::from(sector)))
        .collect())
}
