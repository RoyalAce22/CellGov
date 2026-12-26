//! `map_device_dma_region` (176) for the devices of the storage bus,
//! bus 4.
//!
//! The handler answers the call for device 4 and for each device that
//! lv1's lookup finds absent; see [`cellgov_ps3_abi::lv1::device_bus`].

use cellgov_ps3_abi::lv1::device_bus::{
    storage_bus_device_absent, DMA_MAP_NOT_OPEN_R3, DMA_MAP_NO_DEVICE_R3, DMA_MAP_NO_REGION_R3,
    DMA_STORAGE_DEVICE, STORAGE_BUS, STORAGE_DMA_TABLE_ENTRIES, STORAGE_LV1_BUS_ADDRESSES,
    STORAGE_LV1_DMA_ENTRIES_MAX,
};

use super::dma_map::{lv1_answer, map_memory, mapping_check_r3, partition_region};
use super::{DeviceBusState, OpenDevice};
use crate::answer::{HypercallDisposition, UnmodelledError};
use crate::group::memory::region::MemoryState;
use crate::request::HypercallRequest;

/// The call for a device of bus 4 other than device 4, which the lookup
/// can find.
const OTHER_STORAGE_DEVICE: UnmodelledError = UnmodelledError::new(
    "a map_device_dma_region for the storage bus or for a storage device other than device 4, \
     whose lv1 map path is not modelled",
);

/// A call at a bus address where lv1 can hold a region of its own.
const LV1_STORAGE_REGION: UnmodelledError = UnmodelledError::new(
    "a map_device_dma_region for storage device 4 at a bus address of lv1's own range, whose \
     regions no lv1 read or console capture gives",
);

/// A call while lv1's own mappings and the partition's can fill the
/// disk's mapping table.
const FULL_MAPPING_TABLE: UnmodelledError = UnmodelledError::new(
    "a map_device_dma_region for storage device 4 while the partition holds 60 or more mappings \
     of the storage bus, which fails when lv1's own mappings, at most 4, fill the rest of the \
     disk's 64 mapping entries, and no read gives their number",
);

/// Answers the call for device r4 of bus 4, after the checks of the bus
/// id and of the flags.
///
/// lv1 maps the memory for two bus 1 devices: the disk's controller and
/// the device of storage device 0. The answer carries one mapping and
/// its DMA windows, those of device 4 at the call's bus address.
///
/// The model assumes that:
/// - lv1 holds no region of its own at a bus address outside
///   [`STORAGE_LV1_BUS_ADDRESSES`];
/// - lv1's allocations of its mapping objects and IOPTE objects succeed.
///
/// The model refuses these calls:
/// - a call for the storage bus or for a device from 0 to 6 other than
///   device 4;
/// - a call for device 4 at a bus address of lv1's own range;
/// - a call for device 4 while the partition holds so many mappings of
///   bus 4 that lv1's own can fill the disk's table;
/// - a call that [`map_memory`] refuses.
///
/// Facts: `topic:lv1.device_bus.dma_map_of_storage_device_4`,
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
    if device != DMA_STORAGE_DEVICE {
        return OTHER_STORAGE_DEVICE.refusal(request);
    }
    if state.storage_device_open(device).is_none() {
        return lv1_answer(DMA_MAP_NOT_OPEN_R3);
    }
    let device = OpenDevice {
        bus: STORAGE_BUS,
        device,
    };
    let Some(region) = partition_region(state, device, bus_address) else {
        if STORAGE_LV1_BUS_ADDRESSES.contains(&bus_address) {
            return LV1_STORAGE_REGION.refusal(request);
        }
        return lv1_answer(DMA_MAP_NO_REGION_R3);
    };
    if let Some(r3) = mapping_check_r3(request, state, &region) {
        return lv1_answer(r3);
    }
    let held = state
        .dma_mappings()
        .filter(|mapping| mapping.bus == STORAGE_BUS)
        .count();
    if held + STORAGE_LV1_DMA_ENTRIES_MAX >= STORAGE_DMA_TABLE_ENTRIES {
        return FULL_MAPPING_TABLE.refusal(request);
    }
    map_memory(request, firmware, memory, &region)
}

#[cfg(test)]
#[path = "tests/storage_dma_map_tests.rs"]
mod tests;
