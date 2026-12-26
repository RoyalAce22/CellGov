//! Hypercall 174, `allocate_device_dma_region`: lv1 gives a device of a
//! bus a region of bus addresses for its DMA.
//!
//! The handler answers the call for devices 0, 1 and 2 of bus 1; see
//! [`cellgov_ps3_abi::lv1::device_bus`]. [`super::storage_dma_region`]
//! answers it for bus 4. The state holds each region that the partition
//! allocated.

use cellgov_mem::lanes::{LaneValue, ObjectLanes};
use cellgov_ps3_abi::lv1::call::ALLOCATE_DEVICE_DMA_REGION;
use cellgov_ps3_abi::lv1::device_bus::{
    dma_allocator, dma_region_handler, dma_region_shape_r3, game_os_dma_regions, DmaAllocator,
    DMA_REGION_BUS_RANGE_R3, DMA_REGION_FLAGS_MAX, DMA_REGION_FLAGS_R3, DMA_REGION_FLAGS_RANGE_R3,
    DMA_REGION_NOT_OPEN_R3, DMA_REGION_NO_BUS_R3, DMA_SLOT_COUNT, DMA_SLOT_DEVICES,
    OPEN_DEVICE_BUS_MAX, STORAGE_BUS,
};
use cellgov_ps3_abi::lv1::network::{STATUS_INDICATOR_BUS, STATUS_INDICATOR_DEVICE};
use cellgov_ps3_abi::lv1::status::{zero_extended, LV1_SUCCESS};

use super::storage_dma_region::allocate_storage_region;
use super::{dma_pool, DeviceBusChange, DeviceBusState, OpenDevice};
use crate::answer::{HypercallAnswer, HypercallDisposition, UnmodelledError};
use crate::group::hypercall::Hypercall;
use crate::request::HypercallRequest;

/// The hypercalls this module answers.
pub(crate) const HYPERCALLS: &[Hypercall] = &[Hypercall {
    number: ALLOCATE_DEVICE_DMA_REGION,
    name: "allocate_device_dma_region",
    cost: None,
    handler: |request, input| allocate_region(request, input.firmware, input.groups.device_bus()),
}];

/// Device 0 of bus 1, the network device.
const NETWORK_DEVICE: OpenDevice = OpenDevice {
    bus: STATUS_INDICATOR_BUS,
    device: STATUS_INDICATOR_DEVICE,
};

/// One DMA region that lv1 gave the partition.
///
/// lv1 keeps the partition, the address, the size and the page shift in
/// its region object [OFW-4.93 lv1 a:0x225CAC-0x225CDC]. CellGov's
/// hypervisor runs one partition, so the state keeps no partition.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct DmaRegion {
    /// The bus id, from r3.
    pub bus: u64,
    /// The device id on the bus, from r4.
    pub device: u64,
    /// The bus address that the answer gave in r4.
    pub address: u64,
    /// The size in bytes, from r5.
    pub size: u64,
    /// The page shift, from r6.
    pub page_shift: u64,
}

/// Fields 1 to 5: the bus id, the device id, the address, the size and
/// the page shift.
impl LaneValue for DmaRegion {
    fn lanes(&self, lanes: &mut ObjectLanes) {
        lanes.lane(1, 0, self.bus);
        lanes.lane(2, 0, self.device);
        lanes.lane(3, 0, self.address);
        lanes.lane(4, 0, self.size);
        lanes.lane(5, 0, self.page_shift);
    }
}

/// The call at a firmware whose handler no lv1 image read shows.
const UNREAD_FIRMWARE: UnmodelledError = UnmodelledError::new(
    "an allocate_device_dma_region at a firmware whose lv1 handler is not read",
);

/// The call for bus 2 or 3.
const OTHER_BUS: UnmodelledError = UnmodelledError::new(
    "an allocate_device_dma_region for bus 2 or 3, whose lv1 path is not read",
);

/// The call for a device of bus 1 other than devices 0, 1 and 2.
const OTHER_DEVICE: UnmodelledError = UnmodelledError::new(
    "an allocate_device_dma_region for a device of bus 1 other than devices 0, 1 and 2, whose \
     lv1 path is not read",
);

/// A call for a device whose address allocator no lv1 read gives at the
/// firmware.
const NO_ALLOCATOR: UnmodelledError = UnmodelledError::new(
    "an allocate_device_dma_region for a device whose lv1 address allocator is not read at the \
     firmware",
);

/// A call after the partition holds each captured region of the device.
const NEXT_REGION: UnmodelledError = UnmodelledError::new(
    "an allocate_device_dma_region after the partition holds each region of the device that a \
     console capture gives, whose address depends on lv1's pool state",
);

/// A call whose size and page shift differ from those of the device's
/// next captured region.
const OTHER_SHAPE: UnmodelledError = UnmodelledError::new(
    "an allocate_device_dma_region whose size and page shift no console capture gives for the \
     device's next region, whose address depends on lv1's pool state",
);

/// A call for device 1 or 2 after the partition holds all of its slots.
const SLOTS_TAKEN: UnmodelledError = UnmodelledError::new(
    "an allocate_device_dma_region for device 1 or 2 of bus 1 after the partition holds all six \
     of its slots, whose answer depends on lv1's pool state",
);

/// lv1's own r3 with r4 to r10 cleared.
pub(super) fn lv1_answer(r3: u64) -> HypercallDisposition {
    HypercallDisposition::Answered(HypercallAnswer::lv1_status(r3, []))
}

/// Hypercall 174 allocates a DMA region of r5 bytes with pages of 2^r6 bytes.
///
/// r4 names the device, r3 names its bus, and r7 holds the flags. Each device of bus 1 has its own pool. A successful answer returns the resulting bus address in r4.
///
/// For bus 4, see [`allocate_storage_region`]. For bus 1, the answer depends on the device's held regions:
/// - If the pool is empty, use [`dma_pool::empty_pool_address`].
/// - If the held regions differ from the captured prefix or lv1 freed a
///   region while another remained, use [`dma_pool::refill_address`].
/// - Otherwise, use the next captured region. Refuse the call if that
///   region is absent or its size and page shift differ from the request.
///
/// The model assumes that, until lv1 frees a region of the device, lv1 gives the captured addresses in
/// the captured order. It also assumes that lv1's allocation of its region object succeeds.
///
/// For bus 1, the model refuses a device other than devices 0, 1 and 2. It also refuses firmware with no known handler or allocator. For devices 1 and 2, the model refuses the call when all six slots are in use.
///
/// Facts: `hcall:allocate_device_dma_region`, `topic:lv1.device_bus.dma_region_allocate_path`,
/// `topic:lv1.device_bus.dma_region_pool`,
/// `topic:lv1.device_bus.dma_region_slots_of_devices_1_and_2`,
/// `topic:lv1.device_bus.order_of_the_dma_regions`.
pub(crate) fn allocate_region(
    request: &HypercallRequest,
    firmware: Option<&str>,
    state: &DeviceBusState,
) -> HypercallDisposition {
    let Some(firmware) = firmware.filter(|fw| dma_region_handler(fw).is_some()) else {
        return UNREAD_FIRMWARE.refusal(request);
    };
    let (bus, device, size, page_shift, flags) = (
        request.r(3),
        request.r(4),
        request.r(5),
        request.r(6),
        request.r(7),
    );
    if bus > OPEN_DEVICE_BUS_MAX {
        return lv1_answer(DMA_REGION_BUS_RANGE_R3);
    }
    if flags > DMA_REGION_FLAGS_MAX {
        return lv1_answer(DMA_REGION_FLAGS_RANGE_R3);
    }
    if bus == 0 {
        return lv1_answer(DMA_REGION_NO_BUS_R3);
    }
    if bus == STORAGE_BUS {
        return allocate_storage_region(request, firmware, state);
    }
    if bus != NETWORK_DEVICE.bus {
        return OTHER_BUS.refusal(request);
    }
    let slot_device = DMA_SLOT_DEVICES.contains(&device);
    if device != NETWORK_DEVICE.device && !slot_device {
        return OTHER_DEVICE.refusal(request);
    }
    let open_device = OpenDevice { bus, device };
    if !state.is_open(open_device) {
        return lv1_answer(DMA_REGION_NOT_OPEN_R3);
    }
    if !slot_device && flags != 0 {
        return lv1_answer(DMA_REGION_FLAGS_R3);
    }
    if let Some(r3) = dma_region_shape_r3(size, page_shift) {
        return lv1_answer(r3);
    }
    let held: Vec<DmaRegion> = state.regions_of(open_device).collect();
    if slot_device && held.len() >= DMA_SLOT_COUNT {
        return SLOTS_TAKEN.refusal(request);
    }
    let Some(allocator) = dma_allocator(firmware, bus, device) else {
        return NO_ALLOCATOR.refusal(request);
    };
    if held.is_empty() {
        return first_region(request, allocator);
    }
    let captured: Vec<DmaRegion> = game_os_dma_regions(firmware, bus, device)
        .map(|row| DmaRegion {
            bus,
            device,
            address: row.address,
            size: row.size,
            page_shift: row.page_shift,
        })
        .collect();
    if state.pool_freed(open_device) || !holds_captured_prefix(&captured, &held) {
        return match dma_pool::refill_address(allocator, &held, size, page_shift) {
            Ok(address) => allocated(DmaRegion {
                bus,
                device,
                address,
                size,
                page_shift,
            }),
            Err(error) => error.refusal(request),
        };
    }
    let Some(&region) = captured.get(held.len()) else {
        return NEXT_REGION.refusal(request);
    };
    if (region.size, region.page_shift) != (size, page_shift) {
        return OTHER_SHAPE.refusal(request);
    }
    allocated(region)
}

/// The answer to a call that passed lv1's checks, while the partition
/// holds no block of `allocator`.
pub(super) fn first_region(
    request: &HypercallRequest,
    allocator: &DmaAllocator,
) -> HypercallDisposition {
    let (size, page_shift) = (request.r(5), request.r(6));
    match dma_pool::empty_pool_address(allocator, size, page_shift) {
        Ok(address) => allocated(DmaRegion {
            bus: request.r(3),
            device: request.r(4),
            address,
            size,
            page_shift,
        }),
        Err(error) => error.refusal(request),
    }
}

/// The answer that gives the partition `region`: 0 in r3 and the bus
/// address in r4.
fn allocated(region: DmaRegion) -> HypercallDisposition {
    let mut answer = HypercallAnswer::lv1_status(zero_extended(LV1_SUCCESS), [region.address]);
    answer.push_change(DeviceBusChange::DmaRegionAllocated(region));
    HypercallDisposition::Answered(answer)
}

/// Whether the partition's regions `held` are the device's first captured
/// regions.
///
/// `captured` holds the device's captured regions in the order of the
/// calls. `held` holds the partition's regions of the device in address
/// order.
fn holds_captured_prefix(captured: &[DmaRegion], held: &[DmaRegion]) -> bool {
    let Some(earlier) = captured.get(..held.len()) else {
        return false;
    };
    let mut earlier = earlier.to_vec();
    earlier.sort_unstable();
    earlier == held
}

#[cfg(test)]
#[path = "tests/dma_region_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/dma_region_slot_tests.rs"]
mod slot_tests;

#[cfg(test)]
#[path = "tests/dma_region_rows_tests.rs"]
mod rows_tests;

#[cfg(test)]
#[path = "tests/dma_region_device_2_tests.rs"]
mod device_2_tests;

#[cfg(test)]
#[path = "tests/dma_region_reopen_tests.rs"]
mod reopen_tests;

#[cfg(test)]
#[path = "tests/console_freed_pool_tests.rs"]
mod console_freed_pool_tests;
