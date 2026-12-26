//! `allocate_device_dma_region` (174) for the devices of the storage bus,
//! bus 4.
//!
//! The handler answers the call for device 4 and for each device that
//! lv1's lookup finds absent; see [`cellgov_ps3_abi::lv1::device_bus`].

use cellgov_ps3_abi::lv1::device_bus::{
    dma_allocator, dma_region_shape_r3, storage_bus_device_absent, DMA_REGION_FLAGS_R3,
    DMA_REGION_NOT_OPEN_R3, DMA_REGION_NO_DEVICE_R3, DMA_STORAGE_DEVICE, STORAGE_BUS,
};

use super::dma_region::{first_region, lv1_answer};
use super::DeviceBusState;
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

/// A call while the partition holds a DMA region of a storage device.
const NEXT_STORAGE_REGION: UnmodelledError = UnmodelledError::new(
    "an allocate_device_dma_region for storage device 4 while the partition holds a region of the \
     storage bus, which fails when lv1's own regions and the partition's fill the disk's 64 region \
     entries, and no read gives the number of lv1's own regions",
);

/// Answers the call for device r4 of bus 4, after the checks of the bus
/// id and of the largest flags value.
///
/// The model assumes that:
/// - lv1's own regions leave an entry free in the disk's region table;
/// - lv1's allocation of the disk's second region succeeds;
/// - lv1's allocations of its region objects succeed.
///
/// The model refuses these calls:
/// - a call for the storage bus or for a device from 0 to 6 other than
///   device 4;
/// - a call for device 4 at a firmware whose address allocator for the
///   device is not read;
/// - a call for device 4 while the partition holds a region of bus 4;
/// - a call for a region of more than one I/O segment.
///
/// Facts: `topic:lv1.device_bus.dma_region_of_storage_device_4`,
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
    if state.dma_regions().any(|region| region.bus == STORAGE_BUS) {
        return NEXT_STORAGE_REGION.refusal(request);
    }
    first_region(request, allocator)
}

#[cfg(test)]
#[path = "tests/storage_dma_region_tests.rs"]
mod tests;
