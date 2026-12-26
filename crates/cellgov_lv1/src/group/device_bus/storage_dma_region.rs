//! `allocate_device_dma_region` (174) for the devices of the storage bus,
//! bus 4.
//!
//! The handler answers the call for device 4 and for each device that
//! lv1's lookup finds absent; see [`cellgov_ps3_abi::lv1::device_bus`].

use cellgov_ps3_abi::lv1::device_bus::{
    dma_allocator, dma_region_shape_r3, storage_bus_device_absent, DMA_REGION_FLAGS_R3,
    DMA_REGION_NOT_OPEN_R3, DMA_REGION_NO_DEVICE_R3, DMA_STORAGE_DEVICE, STORAGE_BUS,
    STORAGE_DMA_TABLE_ENTRIES, STORAGE_LV1_DMA_ENTRIES_MAX,
};

use super::dma_region::{lv1_answer, region_beside};
use super::{DeviceBusState, DmaRegion};
use crate::answer::{HypercallDisposition, UnmodelledError};
use crate::request::HypercallRequest;

/// The call for a device of bus 4 other than device 4, which the lookup
/// can find.
const OTHER_STORAGE_DEVICE: UnmodelledError = UnmodelledError::new(
    "an allocate_device_dma_region for the storage bus or for a storage device other than device \
     4, whose lv1 region path is not modelled",
);

/// A call at a firmware for which no lv1 read gives the allocator of
/// device 4.
const NO_STORAGE_ALLOCATOR: UnmodelledError = UnmodelledError::new(
    "an allocate_device_dma_region for storage device 4 at a firmware whose lv1 address allocator \
     for the device is not read",
);

/// A call while lv1's own regions and the partition's can fill the
/// disk's region table.
const FULL_REGION_TABLE: UnmodelledError = UnmodelledError::new(
    "an allocate_device_dma_region for storage device 4 while the partition holds 60 or more \
     regions of the storage bus, which fails when lv1's own regions, at most 4, fill the rest of \
     the disk's 64 region entries, and no read gives their number",
);

/// Answers the call for device r4 of bus 4, after the checks of the bus
/// id and of the largest flags value.
///
/// lv1 allocates two regions of the same shape: one of the disk's
/// controller, whose address the answer gives, and one of the device of
/// storage device 0. When the first allocation fails in a full range, lv1
/// returns its status and keeps no region; see [`region_beside`].
///
/// The model assumes that:
/// - the second search finds a place whenever the first one does;
/// - lv1's allocations of its region and block objects succeed.
///
/// The model refuses these calls:
/// - a call for the storage bus or for a device from 0 to 6 other than
///   device 4;
/// - a call for device 4 at a firmware whose address allocator for the
///   device is not read;
/// - a call for device 4 while the partition holds so many regions of bus
///   4 that lv1's own can fill the disk's table;
/// - a call that the address function refuses, see [`region_beside`].
///
/// Facts: `topic:lv1.device_bus.dma_region_of_storage_device_4`,
/// `topic:lv1.device_bus.entries_of_the_disks_dma_tables`,
/// `topic:lv1.device_bus.full_dma_range`,
/// `lv1.device_bus.dma_map_of_storage_device_4.24`,
/// `topic:lv1.device_bus.storage_bus_lookup`.
pub(super) fn allocate_storage_region(
    request: &HypercallRequest,
    firmware: &str,
    state: &DeviceBusState,
) -> HypercallDisposition {
    let (device, size, page_shift, flags) =
        (request.r(4), request.r(5), request.r(6), request.r(7));
    if storage_bus_device_absent(STORAGE_BUS, device) {
        return lv1_answer(DMA_REGION_NO_DEVICE_R3);
    }
    if device != DMA_STORAGE_DEVICE {
        return OTHER_STORAGE_DEVICE.refusal(request);
    }
    let Some(allocator) = dma_allocator(firmware, STORAGE_BUS, device) else {
        return NO_STORAGE_ALLOCATOR.refusal(request);
    };
    if state.storage_device_open(device).is_none() {
        return lv1_answer(DMA_REGION_NOT_OPEN_R3);
    }
    if flags != 0 {
        return lv1_answer(DMA_REGION_FLAGS_R3);
    }
    if let Some(r3) = dma_region_shape_r3(size, page_shift) {
        return lv1_answer(r3);
    }
    let held: Vec<DmaRegion> = state
        .dma_regions()
        .filter(|region| region.bus == STORAGE_BUS)
        .collect();
    if held.len() + STORAGE_LV1_DMA_ENTRIES_MAX >= STORAGE_DMA_TABLE_ENTRIES {
        return FULL_REGION_TABLE.refusal(request);
    }
    region_beside(request, allocator, state, &held)
}

#[cfg(test)]
#[path = "tests/storage_dma_region_tests.rs"]
mod tests;
