//! `map_device_dma_region` (176) for the devices of the storage bus,
//! bus 4.
//!
//! The handler answers the call for devices 2 to 4 and for each device
//! that lv1's lookup finds absent; see
//! [`cellgov_ps3_abi::lv1::device_bus`].

use cellgov_ps3_abi::lv1::device_bus::{
    storage_bus_device_absent, storage_dma_device, DMA_MAP_NOT_OPEN_R3, DMA_MAP_NO_DEVICE_R3,
    DMA_MAP_NO_REGION_R3, STORAGE_BUS, STORAGE_DMA_TABLE_ENTRIES, STORAGE_LV1_BUS_ADDRESSES,
};

use super::dma_map::{lv1_answer, map_memory, mapping_check_r3, partition_region};
use super::{DeviceBusState, OpenDevice};
use crate::answer::{HypercallDisposition, UnmodelledError};
use crate::group::memory::region::MemoryState;
use crate::request::HypercallRequest;

/// The call for a device of bus 4 other than devices 2 to 4, which the
/// lookup can find.
const OTHER_STORAGE_DEVICE: UnmodelledError = UnmodelledError::new(
    "a map_device_dma_region for the storage bus or for a storage device other than devices 2 to \
     4, whose lv1 map path is not modelled",
);

/// A call at a bus address where lv1 can hold a region of its own.
const LV1_STORAGE_REGION: UnmodelledError = UnmodelledError::new(
    "a map_device_dma_region for storage device 2, 3 or 4 at a bus address of lv1's own range, \
     whose regions no lv1 read or console capture gives",
);

/// A call while lv1's own mappings and the partition's can fill the
/// mapping table that the device uses.
const FULL_MAPPING_TABLE: UnmodelledError = UnmodelledError::new(
    "a map_device_dma_region for storage device 2, 3 or 4 while the partition holds so many \
     mappings of the device that lv1's own can fill the rest of its 64 mapping entries, and no \
     read gives their number",
);

/// A call for device 3 in a region of device 4, or the reverse.
///
/// lv1 finds the region in the list of the controller, which the two
/// devices share. No read follows the call past that lookup.
const OTHER_DISK_DEVICE: UnmodelledError = UnmodelledError::new(
    "a map_device_dma_region for storage device 3 or 4 in a region that the partition allocated \
     for the other of the two devices, whose lv1 path is not read",
);

/// Answers the call for device r4 of bus 4, after the checks of the bus
/// id and of the flags.
///
/// lv1 maps the memory for two bus 1 devices: the device's controller and
/// the device of storage device 0. The answer carries one mapping and
/// its DMA windows, those of the storage device at the call's bus address.
///
/// The model assumes that:
/// - lv1 holds no region of its own at a bus address outside
///   [`STORAGE_LV1_BUS_ADDRESSES`];
/// - lv1's allocations of its mapping objects and IOPTE objects succeed.
///
/// The model refuses these calls:
/// - a call for the storage bus or for a device from 0 to 6 other than
///   devices 2 to 4;
/// - a call for device 2, 3 or 4 at a bus address of lv1's own range;
/// - a call for device 3 in a region of device 4, or the reverse;
/// - a call while lv1's own mappings and the partition's can fill the mapping
///   table that the device uses;
/// - a call that [`map_memory`] refuses.
///
/// Facts: `topic:lv1.device_bus.dma_of_storage_device_2`,
/// `topic:lv1.device_bus.dma_map_of_storage_device_4`,
/// `topic:lv1.device_bus.entries_of_the_disks_dma_tables`,
/// `topic:lv1.device_bus.storage_bus_lookup`.
pub(super) fn map_storage_region(
    request: &HypercallRequest,
    firmware: &str,
    state: &DeviceBusState,
    memory: &MemoryState,
) -> HypercallDisposition {
    let (device, bus_address) = (request.r(4), request.r(6));
    if storage_bus_device_absent(STORAGE_BUS, device) {
        return lv1_answer(DMA_MAP_NO_DEVICE_R3);
    }
    let Some(row) = storage_dma_device(device) else {
        return OTHER_STORAGE_DEVICE.refusal(request);
    };
    if state.storage_device_open(device).is_none() {
        return lv1_answer(DMA_MAP_NOT_OPEN_R3);
    }
    let device = OpenDevice {
        bus: STORAGE_BUS,
        device,
    };
    let Some(region) = partition_region(state, device, bus_address) else {
        if (state.pool_regions_of(device).iter()).any(|region| region.holds(bus_address)) {
            return OTHER_DISK_DEVICE.refusal(request);
        }
        if STORAGE_LV1_BUS_ADDRESSES.contains(&bus_address) {
            return LV1_STORAGE_REGION.refusal(request);
        }
        return lv1_answer(DMA_MAP_NO_REGION_R3);
    };
    if let Some(r3) = mapping_check_r3(request, state, &region) {
        return lv1_answer(r3);
    }
    let held = state.pool_mappings_of(device).count();
    if held + row.lv1_entries_max >= STORAGE_DMA_TABLE_ENTRIES {
        return FULL_MAPPING_TABLE.refusal(request);
    }
    map_memory(request, firmware, memory, &region)
}

#[cfg(test)]
#[path = "tests/storage_dma_map_tests.rs"]
mod tests;
