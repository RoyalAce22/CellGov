//! Hypercall 177, `unmap_device_dma_region`: lv1 removes a DMA mapping
//! that `map_device_dma_region` made for the calling partition.
//!
//! The handler answers the call for devices 0, 1 and 2 of bus 1; see
//! [`cellgov_ps3_abi::lv1::device_bus`]. [`super::storage_dma_unmap`]
//! answers it for bus 4.

use cellgov_mem::DmaWindowChange;
use cellgov_ps3_abi::lv1::call::UNMAP_DEVICE_DMA_REGION;
use cellgov_ps3_abi::lv1::device_bus::{
    dma_unmap_handler, lv1_dma_region, DMA_MAP_DEVICES, DMA_UNMAP_ADDRESS_R3,
    DMA_UNMAP_BUS_RANGE_R3, DMA_UNMAP_LENGTH_R3, DMA_UNMAP_NOT_OPEN_R3, DMA_UNMAP_NO_BUS_R3,
    DMA_UNMAP_NO_MAPPING_R3, OPEN_DEVICE_BUS_MAX, OPEN_DEVICE_READ_BUS, STORAGE_BUS,
};
use cellgov_ps3_abi::lv1::status::{zero_extended, LV1_SUCCESS};

use super::storage_dma_unmap::unmap_storage_region;
use super::{DeviceBusChange, DeviceBusState, DmaMapping, OpenDevice};
use crate::answer::{HypercallAnswer, HypercallDisposition, UnmodelledError};
use crate::group::hypercall::Hypercall;
use crate::group::storage::device_mapping::unmap_takes_a_buffer;
use crate::request::HypercallRequest;

/// The hypercalls this module answers.
pub(crate) const HYPERCALLS: &[Hypercall] = &[Hypercall {
    number: UNMAP_DEVICE_DMA_REGION,
    name: "unmap_device_dma_region",
    cost: None,
    handler: |request, input| {
        let (firmware, groups) = (input.firmware, input.groups);
        let takes_a_buffer = |mapping: &DmaMapping| unmap_takes_a_buffer(mapping, firmware, groups);
        unmap_region(request, firmware, groups.device_bus(), &takes_a_buffer)
    },
}];

/// Whether a DMA mapping holds the buffer of a request that the disk has not
/// completed.
pub(super) type TakesABuffer<'a> = &'a dyn Fn(&DmaMapping) -> bool;

/// The call at a firmware whose handler no lv1 image read shows.
const UNREAD_FIRMWARE: UnmodelledError =
    UnmodelledError::new("an unmap_device_dma_region at a firmware whose lv1 handler is not read");

/// The call for bus 2 or 3.
const OTHER_BUS: UnmodelledError = UnmodelledError::new("an unmap_device_dma_region")
    .when("the bus is 2 or 3")
    .needs("a read of its lv1 path");

/// The call for a device of bus 1 other than devices 0, 1 and 2.
const OTHER_DEVICE: UnmodelledError = UnmodelledError::new(
    "an unmap_device_dma_region for a device of bus 1 other than devices 0, 1 and 2, whose lv1 \
     device no console capture gives",
);

/// The call at a bus address in lv1's own region of the device.
const LV1_REGION: UnmodelledError = UnmodelledError::new(
    "an unmap_device_dma_region in lv1's own DMA region of the device, whose mappings no console \
     capture gives",
);

/// lv1's own r3 with r4 to r10 cleared.
pub(super) fn lv1_answer(r3: u64) -> HypercallDisposition {
    HypercallDisposition::Answered(HypercallAnswer::lv1_status(r3, []))
}

/// Hypercall 177 removes the DMA mapping of r6 bytes at bus address r5 for device r4 of bus r3.
///
/// The partition must supply the mapping's first address and length. A successful answer removes each DMA window of the mapping.
///
/// For bus 4, see [`unmap_storage_region`]. Only that function calls `takes_a_buffer`.
///
/// The model assumes that lv1's region list for the device holds only lv1's captured regions and
/// the partition's regions. It also assumes that lv1's IOPTE clears succeed.
///
/// The call is a refusal if:
/// - no image read shows the handler for `firmware`;
/// - r3 names bus 2 or 3;
/// - r4 names a device of bus 1 other than devices 0, 1 and 2;
/// - the partition holds no mapping at r5 and the address belongs to lv1's own region.
///
/// Facts: `hcall:unmap_device_dma_region`, `topic:lv1.device_bus.dma_unmap_function`,
/// `topic:lv1.device_bus.device_s_dma_unmap_function`,
/// `topic:lv1.device_bus.dma_mapping_lookup_at_208`,
/// `topic:lv1.device_bus.device_0_s_dma_unmap_entry_at_184`.
pub(crate) fn unmap_region(
    request: &HypercallRequest,
    firmware: Option<&str>,
    state: &DeviceBusState,
    takes_a_buffer: TakesABuffer<'_>,
) -> HypercallDisposition {
    let Some(firmware) = firmware.filter(|fw| dma_unmap_handler(fw).is_some()) else {
        return UNREAD_FIRMWARE.refusal(request);
    };
    let (bus, device, bus_address) = (request.r(3), request.r(4), request.r(5));
    if bus > OPEN_DEVICE_BUS_MAX {
        return lv1_answer(DMA_UNMAP_BUS_RANGE_R3);
    }
    if bus == 0 {
        return lv1_answer(DMA_UNMAP_NO_BUS_R3);
    }
    if bus == STORAGE_BUS {
        return unmap_storage_region(request, state, takes_a_buffer);
    }
    if bus != OPEN_DEVICE_READ_BUS {
        return OTHER_BUS.refusal(request);
    }
    if !DMA_MAP_DEVICES.contains(&device) {
        return OTHER_DEVICE.refusal(request);
    }
    let open_device = OpenDevice { bus, device };
    if !state.is_open(open_device) {
        return lv1_answer(DMA_UNMAP_NOT_OPEN_R3);
    }
    if let Some(answer) = unmap_held(request, state, open_device) {
        return answer;
    }
    if lv1_dma_region(firmware, bus, device, bus_address).is_some() {
        return LV1_REGION.refusal(request);
    }
    lv1_answer(DMA_UNMAP_NO_MAPPING_R3)
}

/// The answer to a call for `device` whose r5 lies in a mapping of the
/// partition, or `None` when no mapping of the partition holds r5.
pub(super) fn unmap_held(
    request: &HypercallRequest,
    state: &DeviceBusState,
    device: OpenDevice,
) -> Option<HypercallDisposition> {
    let (bus_address, length) = (request.r(5), request.r(6));
    let mapping = state.mappings_of(device).find(|mapping| {
        bus_address >= mapping.bus_address && bus_address - mapping.bus_address < mapping.length
    })?;
    if bus_address != mapping.bus_address {
        return Some(lv1_answer(DMA_UNMAP_ADDRESS_R3));
    }
    if length != mapping.length {
        return Some(lv1_answer(DMA_UNMAP_LENGTH_R3));
    }
    let mut answer = HypercallAnswer::lv1_status(zero_extended(LV1_SUCCESS), []);
    answer.push_change(DeviceBusChange::DmaRegionUnmapped(mapping));
    answer.dma_windows.push(DmaWindowChange::Unmap {
        bus: device.bus,
        device: device.device,
        bus_address,
        length,
    });
    Some(HypercallDisposition::Answered(answer))
}

#[cfg(test)]
#[path = "tests/dma_unmap_tests.rs"]
mod tests;
