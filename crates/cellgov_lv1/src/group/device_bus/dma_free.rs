//! Hypercall 175, `free_device_dma_region`: lv1 frees a DMA region that
//! `allocate_device_dma_region` gave the calling partition.
//!
//! The handler answers the call for devices 0, 1 and 2 of bus 1; see
//! [`cellgov_ps3_abi::lv1::device_bus`]. [`super::storage_dma_free`]
//! answers it for bus 4.

use cellgov_ps3_abi::lv1::call::FREE_DEVICE_DMA_REGION;
use cellgov_ps3_abi::lv1::device_bus::{
    dma_free_handler, lv1_dma_region, DMA_FREE_ADDRESS_R3, DMA_FREE_BUSY_R3, DMA_FREE_BUS_RANGE_R3,
    DMA_FREE_NOT_OPEN_R3, DMA_FREE_NO_BUS_R3, DMA_FREE_NO_REGION_R3, DMA_MAP_DEVICES,
    OPEN_DEVICE_BUS_MAX, OPEN_DEVICE_READ_BUS, STORAGE_BUS,
};
use cellgov_ps3_abi::lv1::status::{zero_extended, LV1_SUCCESS};

use super::dma_map::partition_region;
use super::storage_dma_free::free_storage_region;
use super::{DeviceBusChange, DeviceBusState, OpenDevice};
use crate::answer::{HypercallAnswer, HypercallDisposition, UnmodelledError};
use crate::group::hypercall::Hypercall;
use crate::request::HypercallRequest;

/// The hypercalls this module answers.
pub(crate) const HYPERCALLS: &[Hypercall] = &[Hypercall {
    number: FREE_DEVICE_DMA_REGION,
    name: "free_device_dma_region",
    cost: None,
    handler: |request, input| free_region(request, input.firmware, input.groups.device_bus()),
}];

/// The call at a firmware whose handler no lv1 image read shows.
const UNREAD_FIRMWARE: UnmodelledError =
    UnmodelledError::new("a free_device_dma_region at a firmware whose lv1 handler is not read");

/// The call for bus 2 or 3.
const OTHER_BUS: UnmodelledError = UnmodelledError::new("a free_device_dma_region")
    .when("the bus is 2 or 3")
    .needs("a read of its lv1 path");

/// The call for a device of bus 1 other than devices 0, 1 and 2.
const OTHER_DEVICE: UnmodelledError = UnmodelledError::new(
    "a free_device_dma_region for a device of bus 1 other than devices 0, 1 and 2, whose lv1 \
     device no console capture gives",
);

/// The call at the address of lv1's own region of the device.
const LV1_REGION: UnmodelledError = UnmodelledError::new(
    "a free_device_dma_region in lv1's own DMA region of the device, whose mappings no console \
     capture gives",
);

/// lv1's own r3 with r4 to r10 cleared.
pub(super) fn lv1_answer(r3: u64) -> HypercallDisposition {
    HypercallDisposition::Answered(HypercallAnswer::lv1_status(r3, []))
}

/// Hypercall 175 frees the DMA region at bus address r5 of device r4 of bus r3.
///
/// To free a region, pass its first address after you remove all of its mappings. When the partition supplies the first address of lv1's own region, the model refuses the call.
///
/// After a free, the next allocation uses [`super::dma_pool::refill_address`] if the device still has partition regions. If the partition holds no region, the next allocation uses [`super::dma_pool::empty_pool_address`].
///
/// For bus 4, see [`free_storage_region`].
///
/// The model assumes that lv1's region list for the device holds only lv1's captured regions and
/// the partition's regions.
///
/// The model also refuses the call if:
/// - no image read shows the handler for `firmware`;
/// - r3 names bus 2 or 3;
/// - r4 names a device of bus 1 other than devices 0, 1 and 2.
///
/// Facts: `hcall:free_device_dma_region`, `topic:lv1.device_bus.dma_region_free_path`,
/// `topic:lv1.device_bus.dma_region_free_function_of_a_device`,
/// `topic:lv1.device_bus.dma_region_free_method`.
pub(crate) fn free_region(
    request: &HypercallRequest,
    firmware: Option<&str>,
    state: &DeviceBusState,
) -> HypercallDisposition {
    let Some(firmware) = firmware.filter(|fw| dma_free_handler(fw).is_some()) else {
        return UNREAD_FIRMWARE.refusal(request);
    };
    let (bus, device, bus_address) = (request.r(3), request.r(4), request.r(5));
    if bus > OPEN_DEVICE_BUS_MAX {
        return lv1_answer(DMA_FREE_BUS_RANGE_R3);
    }
    if bus == 0 {
        return lv1_answer(DMA_FREE_NO_BUS_R3);
    }
    if bus == STORAGE_BUS {
        return free_storage_region(request, state);
    }
    if bus != OPEN_DEVICE_READ_BUS {
        return OTHER_BUS.refusal(request);
    }
    if !DMA_MAP_DEVICES.contains(&device) {
        return OTHER_DEVICE.refusal(request);
    }
    let open_device = OpenDevice { bus, device };
    if !state.is_open(open_device) {
        return lv1_answer(DMA_FREE_NOT_OPEN_R3);
    }
    if let Some(answer) = free_held(request, state, open_device) {
        return answer;
    }
    let Some(own) = lv1_dma_region(firmware, bus, device, bus_address) else {
        return lv1_answer(DMA_FREE_NO_REGION_R3);
    };
    // lv1's find returns lv1's own region, and the address check at
    // +48 runs before the free method reads the region's mappings
    // [OFW-4.93 lv1 a:0x22799C-0x2279C0] [OFW-4.93 lv1 a:0x2262AC-0x2262B4].
    if bus_address != own.address {
        return lv1_answer(DMA_FREE_ADDRESS_R3);
    }
    LV1_REGION.refusal(request)
}

/// The answer to a call for `device` whose r5 lies in a region of the
/// partition, or `None` when no region of the partition holds r5.
pub(super) fn free_held(
    request: &HypercallRequest,
    state: &DeviceBusState,
    device: OpenDevice,
) -> Option<HypercallDisposition> {
    let bus_address = request.r(5);
    let region = partition_region(state, device, bus_address)?;
    if bus_address != region.address {
        return Some(lv1_answer(DMA_FREE_ADDRESS_R3));
    }
    let mapped = state.mappings_of(device).any(|mapping| {
        mapping.bus_address >= region.address && mapping.bus_address - region.address < region.size
    });
    if mapped {
        return Some(lv1_answer(DMA_FREE_BUSY_R3));
    }
    let mut answer = HypercallAnswer::lv1_status(zero_extended(LV1_SUCCESS), []);
    answer.push_change(DeviceBusChange::DmaRegionFreed(region));
    Some(HypercallDisposition::Answered(answer))
}

#[cfg(test)]
#[path = "tests/dma_free_tests.rs"]
mod tests;
