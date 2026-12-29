//! `allocate_device_dma_region` (174) for the devices of the storage bus,
//! bus 4.
//!
//! The handler answers the call for devices 2 and 4 and for each device
//! that lv1's lookup finds absent; see
//! [`cellgov_ps3_abi::lv1::device_bus`].

use cellgov_ps3_abi::lv1::device_bus::{
    dma_allocator, dma_region_shape_r3, storage_bus_device_absent, storage_dma_device,
    DMA_REGION_FLAGS_R3, DMA_REGION_NOT_OPEN_R3, DMA_REGION_NO_DEVICE_R3, STORAGE_BUS,
    STORAGE_DMA_TABLE_ENTRIES, STORAGE_PAIR_DMA_SEGMENTS,
};
use cellgov_ps3_abi::lv1::status::{zero_extended, LV1_SUCCESS};

use super::dma_region::{lv1_answer, region_beside};
use super::{DeviceBusState, DmaRegion, OpenDevice};
use crate::answer::{HypercallDisposition, UnmodelledError};
use crate::request::HypercallRequest;

/// The call for a device of bus 4 other than devices 2 and 4, which the
/// lookup can find.
const OTHER_STORAGE_DEVICE: UnmodelledError = UnmodelledError::new(
    "an allocate_device_dma_region for the storage bus or for a storage device other than devices \
     2 and 4, whose lv1 region path is not modelled",
);

/// A call at a firmware for which no lv1 read gives the allocator of the
/// device.
const NO_STORAGE_ALLOCATOR: UnmodelledError = UnmodelledError::new(
    "an allocate_device_dma_region for storage device 2 or 4 at a firmware whose lv1 address \
     allocator for the device is not read",
);

/// A call while lv1's own regions and the partition's can fill the
/// region table that the device uses.
const FULL_REGION_TABLE: UnmodelledError = UnmodelledError::new(
    "an allocate_device_dma_region for storage device 2 or 4 while the partition holds so many \
     regions of the device that lv1's own can fill the rest of its 64 region entries, and no read \
     gives their number",
);

/// A call while the partition's regions of devices 2 and 4 can fill the
/// range of the second regions, which the two devices share.
const FULL_PAIR_RANGE: UnmodelledError = UnmodelledError::new(
    "an allocate_device_dma_region for storage device 2 or 4 while the partition holds 4 or more \
     regions of the two devices, whose second regions can fill the 4 I/O segments that the devices \
     share, and their places are not modelled",
);

/// Answers the call for device r4 of bus 4, after the checks of the bus
/// id and of the largest flags value.
///
/// lv1 allocates two regions of the same shape: one of the device's
/// controller, whose address the answer gives, and one of the device of
/// storage device 0. When the first allocation fails in a full range, lv1
/// returns its status and keeps no region; see [`region_beside`].
///
/// The model assumes that:
/// - only the second regions of devices 2 and 4 hold segments of the range
///   of the second regions;
/// - lv1's allocations of its region and block objects succeed.
///
/// The model refuses these calls:
/// - a call for the storage bus or for a device from 0 to 6 other than
///   devices 2 and 4;
/// - a call at a firmware whose address allocator for the device is not
///   read;
/// - a call while the partition holds so many regions of the device that
///   lv1's own can fill the device's table;
/// - a call whose second region can find its range full, because the
///   partition holds [`STORAGE_PAIR_DMA_SEGMENTS`] or more regions of the
///   two devices;
/// - a call that the address function refuses, see [`region_beside`].
///
/// Facts: `topic:lv1.device_bus.dma_of_storage_device_2`,
/// `topic:lv1.device_bus.dma_region_of_storage_device_4`,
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
    let Some(row) = storage_dma_device(device) else {
        return OTHER_STORAGE_DEVICE.refusal(request);
    };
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
        .regions_of(OpenDevice {
            bus: STORAGE_BUS,
            device,
        })
        .collect();
    if held.len() + row.lv1_entries_max >= STORAGE_DMA_TABLE_ENTRIES {
        return FULL_REGION_TABLE.refusal(request);
    }
    let first = region_beside(request, allocator, state, &held);
    if allocates(&first) && pair_range_can_be_full(state) {
        return FULL_PAIR_RANGE.refusal(request);
    }
    first
}

/// Whether `disposition` gives the partition a region.
fn allocates(disposition: &HypercallDisposition) -> bool {
    matches!(
        disposition,
        HypercallDisposition::Answered(answer) if answer.r3 == zero_extended(LV1_SUCCESS)
    )
}

/// Whether the second regions of the storage devices can hold each
/// segment of their range.
///
/// Each held segment holds a region
/// [OFW-4.93 lv1 a:0x22ABBC-0x22AC14] [OFW-4.93 lv1 a:0x22AC68-0x22AC98].
/// The regions of one device alone can fill the range too, when its own
/// range has a free segment. A block keeps its size and its regions keep
/// their places after a free of the other device's region
/// [OFW-4.93 lv1 a:0x22AB28-0x22AB88], so the blocks of the two ranges can
/// differ.
fn pair_range_can_be_full(state: &DeviceBusState) -> bool {
    let all = state
        .dma_regions()
        .filter(|region| region.bus == STORAGE_BUS)
        .count();
    all >= STORAGE_PAIR_DMA_SEGMENTS
}

#[cfg(test)]
#[path = "tests/storage_dma_region_tests.rs"]
mod tests;
