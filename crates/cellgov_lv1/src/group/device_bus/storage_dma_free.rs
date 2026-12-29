//! `free_device_dma_region` (175) for the devices of the storage bus,
//! bus 4.
//!
//! The handler answers the call for devices 2 to 4 and for each device
//! that lv1's lookup finds absent; see
//! [`cellgov_ps3_abi::lv1::device_bus`].

use cellgov_ps3_abi::lv1::device_bus::{
    storage_bus_device_absent, storage_dma_device, DMA_FREE_NOT_OPEN_R3, DMA_FREE_NO_DEVICE_R3,
    DMA_FREE_NO_REGION_R3, STORAGE_BUS, STORAGE_LV1_BUS_ADDRESSES,
};

use super::dma_free::{free_held, lv1_answer};
use super::{DeviceBusState, OpenDevice};
use crate::answer::{HypercallDisposition, UnmodelledError};
use crate::request::HypercallRequest;

/// The call for a device of bus 4 other than devices 2 to 4, which the
/// lookup can find.
const OTHER_STORAGE_DEVICE: UnmodelledError = UnmodelledError::new(
    "a free_device_dma_region for the storage bus or for a storage device other than devices 2 to \
     4, whose lv1 free path is not modelled",
);

/// A call at a bus address where lv1 can hold a region of its own.
const LV1_STORAGE_REGION: UnmodelledError = UnmodelledError::new(
    "a free_device_dma_region for storage device 2, 3 or 4 at a bus address of lv1's own range, \
     whose regions no lv1 read or console capture gives",
);

/// A call for device 3 at a region of device 4, or the reverse.
///
/// lv1 finds the region in the list of the controller, which the two
/// devices share. No read follows the call past that lookup.
const OTHER_DISK_DEVICE: UnmodelledError = UnmodelledError::new(
    "a free_device_dma_region for storage device 3 or 4 at a region that the partition allocated \
     for the other of the two devices, whose lv1 path is not read",
);

/// Answers the call for device r4 of bus 4, after the check of the bus id.
///
/// lv1 frees the region of the device's controller, then the second region
/// that it made for the device of storage device 0. The answer carries one
/// change for the first region, and the state then removes the second one
/// too.
///
/// The model assumes that lv1 holds no region of its own at a bus address
/// outside [`STORAGE_LV1_BUS_ADDRESSES`].
///
/// The model refuses these calls:
/// - a call for the storage bus or for a device from 0 to 6 other than
///   devices 2 to 4;
/// - a call for device 2, 3 or 4 at a bus address of lv1's own range;
/// - a call for device 3 at a region of device 4, or the reverse.
///
/// Facts: `topic:lv1.device_bus.dma_of_storage_device_2`,
/// `topic:lv1.device_bus.dma_free_of_storage_device_4`,
/// `topic:lv1.device_bus.storage_bus_lookup`.
pub(super) fn free_storage_region(
    request: &HypercallRequest,
    state: &DeviceBusState,
) -> HypercallDisposition {
    let (device, bus_address) = (request.r(4), request.r(5));
    if storage_bus_device_absent(STORAGE_BUS, device) {
        return lv1_answer(DMA_FREE_NO_DEVICE_R3);
    }
    if storage_dma_device(device).is_none() {
        return OTHER_STORAGE_DEVICE.refusal(request);
    }
    if state.storage_device_open(device).is_none() {
        return lv1_answer(DMA_FREE_NOT_OPEN_R3);
    }
    let device = OpenDevice {
        bus: STORAGE_BUS,
        device,
    };
    if let Some(answer) = free_held(request, state, device) {
        return answer;
    }
    if (state.pool_regions_of(device).iter()).any(|region| region.holds(bus_address)) {
        return OTHER_DISK_DEVICE.refusal(request);
    }
    if STORAGE_LV1_BUS_ADDRESSES.contains(&bus_address) {
        return LV1_STORAGE_REGION.refusal(request);
    }
    lv1_answer(DMA_FREE_NO_REGION_R3)
}

#[cfg(test)]
#[path = "tests/storage_dma_free_tests.rs"]
mod tests;
