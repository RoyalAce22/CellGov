//! `unmap_device_dma_region` (177) for the devices of the storage bus,
//! bus 4.
//!
//! The handler answers the call for devices 2 to 4 and for each device
//! that lv1's lookup finds absent; see
//! [`cellgov_ps3_abi::lv1::device_bus`].

use cellgov_ps3_abi::lv1::device_bus::{
    storage_bus_device_absent, storage_dma_device, DMA_UNMAP_NOT_OPEN_R3, DMA_UNMAP_NO_DEVICE_R3,
    DMA_UNMAP_NO_MAPPING_R3, STORAGE_BUS, STORAGE_LV1_BUS_ADDRESSES,
};

use super::dma_unmap::{lv1_answer, unmap_held, TakesABuffer};
use super::{DeviceBusState, OpenDevice};
use crate::answer::{HypercallDisposition, UnmodelledError};
use crate::request::HypercallRequest;

/// The call for a device of bus 4 other than devices 2 to 4, which the
/// lookup can find.
const OTHER_STORAGE_DEVICE: UnmodelledError = UnmodelledError::new(
    "an unmap_device_dma_region for the storage bus or for a storage device other than devices 2 \
     to 4, whose lv1 unmap path is not modelled",
);

/// A call for device 3 at a mapping of device 4, or the reverse.
///
/// lv1 finds the mapping in the regions of the controller, which the two
/// devices share. No read follows the call past that lookup.
const OTHER_DISK_DEVICE: UnmodelledError = UnmodelledError::new(
    "an unmap_device_dma_region for storage device 3 or 4 at a mapping that the partition made \
     for the other of the two devices, whose lv1 path is not read",
);

/// A call at a bus address where lv1 can hold a region of its own.
const LV1_STORAGE_REGION: UnmodelledError = UnmodelledError::new(
    "an unmap_device_dma_region for storage device 2, 3 or 4 at a bus address of lv1's own range, \
     whose mappings no lv1 read or console capture gives",
);

/// A call that unmaps the buffer of a request that the disk has not
/// completed.
///
/// lv1 removes the mapping. A request that waits behind another one then
/// completes with an error. No source shows how a transfer that is under way
/// ends.
///
/// Facts: `topic:lv1.storage.transfer_mapping`.
const BUFFER_IN_USE: UnmodelledError = UnmodelledError::new(
    "an unmap_device_dma_region for the disk or the flash device that unmaps the buffer of a \
     request that the disk has not completed",
);

/// Answers the call for device r4 of bus 4, after the check of the bus id.
/// `takes_a_buffer` tells whether a mapping holds the buffer of a request
/// that the disk has not completed.
///
/// lv1 removes the mapping of the device's controller, then the second
/// mapping that it made for the device of storage device 0. The answer
/// removes the one mapping that the state keeps for both, and its DMA
/// windows.
///
/// The model assumes that:
/// - lv1 holds no region of its own at a bus address outside
///   [`STORAGE_LV1_BUS_ADDRESSES`];
/// - lv1's IOPTE clears succeed for both mappings.
///
/// The model refuses these calls:
/// - a call for the storage bus or for a device from 0 to 6 other than
///   devices 2 to 4;
/// - a call for device 2, 3 or 4 at a bus address of lv1's own range;
/// - a call for device 3 at a mapping of device 4, or the reverse;
/// - a call that unmaps a mapping for which `takes_a_buffer` is true.
///
/// Facts: `topic:lv1.device_bus.dma_of_storage_device_2`,
/// `topic:lv1.device_bus.dma_unmap_of_storage_device_4`,
/// `topic:lv1.device_bus.storage_bus_lookup`.
pub(super) fn unmap_storage_region(
    request: &HypercallRequest,
    state: &DeviceBusState,
    takes_a_buffer: TakesABuffer<'_>,
) -> HypercallDisposition {
    let (device, bus_address) = (request.r(4), request.r(5));
    if storage_bus_device_absent(STORAGE_BUS, device) {
        return lv1_answer(DMA_UNMAP_NO_DEVICE_R3);
    }
    if storage_dma_device(device).is_none() {
        return OTHER_STORAGE_DEVICE.refusal(request);
    }
    if state.storage_device_open(device).is_none() {
        return lv1_answer(DMA_UNMAP_NOT_OPEN_R3);
    }
    let device = OpenDevice {
        bus: STORAGE_BUS,
        device,
    };
    if let Some(answer) = unmap_held(request, state, device) {
        // The call that names a mapping by its first byte and its length
        // unmaps it.
        let unmapped = state
            .mappings_of(device)
            .find(|mapping| (mapping.bus_address, mapping.length) == (bus_address, request.r(6)));
        if unmapped.is_some_and(|mapping| takes_a_buffer(&mapping)) {
            return BUFFER_IN_USE.refusal(request);
        }
        return answer;
    }
    let held_by_other = state.pool_mappings_of(device).any(|mapping| {
        (bus_address.checked_sub(mapping.bus_address)).is_some_and(|offset| offset < mapping.length)
    });
    if held_by_other {
        return OTHER_DISK_DEVICE.refusal(request);
    }
    if STORAGE_LV1_BUS_ADDRESSES.contains(&bus_address) {
        return LV1_STORAGE_REGION.refusal(request);
    }
    lv1_answer(DMA_UNMAP_NO_MAPPING_R3)
}

#[cfg(test)]
#[path = "tests/storage_dma_unmap_tests.rs"]
mod tests;
