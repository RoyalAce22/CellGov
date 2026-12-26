//! Hypercall 176, `map_device_dma_region`: lv1 maps memory of the
//! partition at bus addresses of a DMA region of a device.
//!
//! The handler answers the call for devices 0, 1 and 2 of bus 1; see
//! [`cellgov_ps3_abi::lv1::device_bus`]. [`super::storage_dma_map`]
//! answers it for bus 4. The state holds each mapping that lv1 made for
//! the partition.

use cellgov_mem::lanes::{LaneValue, ObjectLanes};
use cellgov_mem::{DmaWindow, DmaWindowChange};
use cellgov_ps3_abi::lv1::call::MAP_DEVICE_DMA_REGION;
use cellgov_ps3_abi::lv1::device_bus::{
    dma_map_alignment_r3, dma_map_handler, dma_map_range_free, lv1_dma_region, DMA_MAP_BUSY_R3,
    DMA_MAP_BUS_RANGE_R3, DMA_MAP_DEVICES, DMA_MAP_FLAGS_MASK, DMA_MAP_FLAGS_R3, DMA_MAP_IOPTE_R3,
    DMA_MAP_LENGTH_R3, DMA_MAP_NOT_OPEN_R3, DMA_MAP_NO_BUS_R3, DMA_MAP_NO_REGION_R3,
    GAME_OS_DMA_MAP_FLAGS, OPEN_DEVICE_BUS_MAX, REAL_MODE_IO_PAGE_SHIFT_MAX, STORAGE_BUS,
};
use cellgov_ps3_abi::lv1::network::{STATUS_INDICATOR_BUS, STATUS_INDICATOR_DEVICE};
use cellgov_ps3_abi::lv1::status::{zero_extended, LV1_SUCCESS};

use super::storage_dma_map::map_storage_region;
use super::{DeviceBusChange, DeviceBusState, DmaRegion, OpenDevice};
use crate::answer::{HypercallAnswer, HypercallDisposition, UnmodelledError};
use crate::group::hypercall::Hypercall;
use crate::group::memory::page_table::PAGE_TABLE_STORAGE_BASE;
use crate::group::memory::region::{real_mode_size, MemoryState};
use crate::request::HypercallRequest;

/// The hypercalls this module answers.
pub(crate) const HYPERCALLS: &[Hypercall] = &[Hypercall {
    number: MAP_DEVICE_DMA_REGION,
    name: "map_device_dma_region",
    cost: None,
    handler: |request, input| {
        map_region(
            request,
            input.firmware,
            input.groups.device_bus(),
            input.groups.memory().regions(),
        )
    },
}];

/// Device 0 of bus 1, the network device.
const NETWORK_DEVICE: OpenDevice = OpenDevice {
    bus: STATUS_INDICATOR_BUS,
    device: STATUS_INDICATOR_DEVICE,
};

/// One mapping that lv1 made in a DMA region of the partition.
///
/// lv1 keeps the partition, the offset of the bus address in the region,
/// the logical partition address and the length in its mapping object
/// [OFW-4.93 lv1 a:0x225E78-0x225EB4]. CellGov's hypervisor runs one
/// partition, so the state keeps no partition. The state keeps no IOPTE.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct DmaMapping {
    /// The bus id, from r3.
    pub bus: u64,
    /// The device id on the bus, from r4.
    pub device: u64,
    /// The bus address of the mapping's first byte, from r6.
    pub bus_address: u64,
    /// The logical partition address of the memory, from r5.
    pub lpar_address: u64,
    /// The length in bytes, from r7.
    pub length: u64,
}

/// Fields 1 to 5: the bus id, the device id, the bus address, the
/// logical partition address and the length.
impl LaneValue for DmaMapping {
    fn lanes(&self, lanes: &mut ObjectLanes) {
        lanes.lane(1, 0, self.bus);
        lanes.lane(2, 0, self.device);
        lanes.lane(3, 0, self.bus_address);
        lanes.lane(4, 0, self.lpar_address);
        lanes.lane(5, 0, self.length);
    }
}

/// The call at a firmware whose handler no lv1 image read shows.
const UNREAD_FIRMWARE: UnmodelledError =
    UnmodelledError::new("a map_device_dma_region at a firmware whose lv1 handler is not read");

/// The call for bus 2 or 3.
const OTHER_BUS: UnmodelledError =
    UnmodelledError::new("a map_device_dma_region for bus 2 or 3, whose lv1 path is not read");

/// The call for a device of bus 1 other than devices 0, 1 and 2.
const OTHER_DEVICE: UnmodelledError = UnmodelledError::new(
    "a map_device_dma_region for a device of bus 1 other than devices 0, 1 and 2, whose lv1 \
     device no console capture gives",
);

/// A call in lv1's own region of the device past the length check.
const LV1_REGION: UnmodelledError = UnmodelledError::new(
    "a map_device_dma_region in lv1's own DMA region of the device, whose mappings no console \
     capture gives",
);

/// A call whose memory is not all in one region of the partition memory
/// that CellGov holds.
const OUTSIDE_MEMORY: UnmodelledError = UnmodelledError::new(
    "a map_device_dma_region whose memory is not all in the real mode region or all in one \
     allocated region, so CellGov has no one real address for its DMA window",
);

/// A call whose flags differ from those of the kernel's calls.
const OTHER_FLAGS: UnmodelledError = UnmodelledError::new(
    "a map_device_dma_region whose IOPTE flags are not 0xE000000000000000, whose access rights a \
     DMA window does not hold",
);

/// A call that maps the real mode region with an I/O page above 1 MB.
const REAL_MODE_PAGE_SIZE: UnmodelledError = UnmodelledError::new(
    "a map_device_dma_region of the real mode region with an I/O page above 1 MB, which lv1 \
     refuses when the region's pages are smaller, and no read gives their size",
);

/// A call whose memory CellGov holds no storage for, so the device's DMA
/// window has no real address.
const NO_STORAGE: UnmodelledError = UnmodelledError::new(
    "a map_device_dma_region whose memory CellGov holds no storage for, so its DMA window has \
     no real address",
);

/// lv1's own r3 with r4 to r10 cleared.
pub(super) fn lv1_answer(r3: u64) -> HypercallDisposition {
    HypercallDisposition::Answered(HypercallAnswer::lv1_status(r3, []))
}

/// Whether I/O pages of one size can map a range of partition memory.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum IoPageFit {
    /// Each check passes.
    Fits,
    /// The allocated region that holds the first byte has smaller pages, so
    /// lv1 refuses the call.
    AboveRegionPage,
    /// The range is not all in one region of partition memory.
    OutsideMemory,
    /// The range is in the real mode region and the I/O page is above
    /// [`REAL_MODE_IO_PAGE_SHIFT_MAX`].
    AboveRealModeMax,
}

/// Checks I/O pages of 2^`page_shift` bytes against the `length` bytes at
/// `lpar_address`.
///
/// The checks run in this order:
/// 1. the page size of the allocated region;
/// 2. the memory;
/// 3. the real mode maximum.
pub(super) fn io_page_fit(
    firmware: &str,
    memory: &MemoryState,
    lpar_address: u64,
    length: u64,
    page_shift: u64,
) -> IoPageFit {
    let allocated = memory.regions().iter().find(|region| {
        lpar_address
            .checked_sub(region.lpar_address)
            .is_some_and(|offset| offset < region.size)
    });
    if allocated.is_some_and(|region| page_shift > u64::from(region.page_size_exp)) {
        return IoPageFit::AboveRegionPage;
    }
    if !in_partition_memory(firmware, memory, lpar_address, length) {
        return IoPageFit::OutsideMemory;
    }
    if allocated.is_none() && page_shift > REAL_MODE_IO_PAGE_SHIFT_MAX {
        return IoPageFit::AboveRealModeMax;
    }
    IoPageFit::Fits
}

/// Whether the `length` bytes at `lpar_address` are all in one region of
/// partition memory.
///
/// The partition memory that CellGov holds is the real mode region at
/// base 0 and each region that `allocate_memory` created.
fn in_partition_memory(
    firmware: &str,
    memory: &MemoryState,
    lpar_address: u64,
    length: u64,
) -> bool {
    let Some(end) = lpar_address.checked_add(length) else {
        return false;
    };
    if real_mode_size(firmware).is_some_and(|size| end <= size) {
        return true;
    }
    memory.regions().iter().any(|region| {
        region.lpar_address <= lpar_address
            && region
                .lpar_address
                .checked_add(region.size)
                .is_some_and(|region_end| end <= region_end)
    })
}

/// The real address of the `length` bytes at `lpar_address`, or `None`
/// when CellGov holds no storage for all of them.
///
/// CellGov holds the partition memory in two kinds of storage:
/// - the real mode region of `firmware`, at real address 0 below the
///   page table storage, so the real address is the logical partition
///   address;
/// - the storage of each region that `allocate_memory` created, at the
///   same offset from the region's storage.
fn real_of(firmware: &str, memory: &MemoryState, lpar_address: u64, length: u64) -> Option<u64> {
    let end = lpar_address.checked_add(length)?;
    let real_mode_end = real_mode_size(firmware).map(|size| size.min(PAGE_TABLE_STORAGE_BASE));
    if real_mode_end.is_some_and(|limit| end <= limit) {
        return Some(lpar_address);
    }
    let region = memory.regions().iter().find(|region| {
        region.lpar_address <= lpar_address
            && region
                .lpar_address
                .checked_add(region.size)
                .is_some_and(|region_end| end <= region_end)
    })?;
    memory
        .storage_of(region)
        .map(|real| real + (lpar_address - region.lpar_address))
}

/// Hypercall 176 maps r7 bytes at logical partition address r5 to bus address r6.
///
/// r4 names the device, r3 names its bus, and r8 holds the IOPTE flags. Each device has its own DMA mappings. A successful answer carries the mapping and a DMA window at the memory's real address (see [`real_of`]).
///
/// For bus 4, see [`map_storage_region`].
///
/// The model assumes that lv1's region list for the device holds only lv1's captured regions and
/// the partition's regions. It also assumes that lv1's allocations of the mapping object and of
/// its IOPTE objects succeed.
///
/// The call is a refusal if:
/// - no image read shows the handler for `firmware`;
/// - r3 names bus 2 or 3;
/// - r4 names a device of bus 1 other than devices 0, 1 and 2;
/// - r6 names lv1's own region and the length passes its check;
/// - r8 differs from [`GAME_OS_DMA_MAP_FLAGS`];
/// - the logical partition range is not all in one region of partition memory;
/// - the range is in the real mode region and the DMA region has pages above 1 MB;
/// - CellGov has no storage for the range.
///
/// Facts: `hcall:map_device_dma_region`, `topic:lv1.device_bus.dma_map_function`,
/// `topic:lv1.device_bus.device_s_dma_map_function`,
/// `topic:lv1.device_bus.device_0_s_dma_map_entry_at_168`,
/// `topic:lv1.device_bus.dma_map_of_devices_1_and_2_of_bus_1`.
pub(crate) fn map_region(
    request: &HypercallRequest,
    firmware: Option<&str>,
    state: &DeviceBusState,
    memory: &MemoryState,
) -> HypercallDisposition {
    let Some(firmware) = firmware.filter(|fw| dma_map_handler(fw).is_some()) else {
        return UNREAD_FIRMWARE.refusal(request);
    };
    let (bus, device, bus_address, length, flags) = (
        request.r(3),
        request.r(4),
        request.r(6),
        request.r(7),
        request.r(8),
    );
    if bus > OPEN_DEVICE_BUS_MAX {
        return lv1_answer(DMA_MAP_BUS_RANGE_R3);
    }
    if flags & !DMA_MAP_FLAGS_MASK != 0 {
        return lv1_answer(DMA_MAP_FLAGS_R3);
    }
    if bus == 0 {
        return lv1_answer(DMA_MAP_NO_BUS_R3);
    }
    if bus == STORAGE_BUS {
        return map_storage_region(request, firmware, state, memory);
    }
    if bus != NETWORK_DEVICE.bus {
        return OTHER_BUS.refusal(request);
    }
    if !DMA_MAP_DEVICES.contains(&device) {
        return OTHER_DEVICE.refusal(request);
    }
    let open_device = OpenDevice { bus, device };
    if !state.is_open(open_device) {
        return lv1_answer(DMA_MAP_NOT_OPEN_R3);
    }
    if let Some(region) = partition_region(state, open_device, bus_address) {
        if let Some(r3) = mapping_check_r3(request, state, &region) {
            return lv1_answer(r3);
        }
        return map_memory(request, firmware, memory, &region);
    }
    let Some(own) = lv1_dma_region(firmware, bus, device, bus_address) else {
        return lv1_answer(DMA_MAP_NO_REGION_R3);
    };
    if length == 0 || length > own.size {
        return lv1_answer(DMA_MAP_LENGTH_R3);
    }
    LV1_REGION.refusal(request)
}

/// The partition's region of `device` that holds `bus_address`.
pub(super) fn partition_region(
    state: &DeviceBusState,
    device: OpenDevice,
    bus_address: u64,
) -> Option<DmaRegion> {
    state
        .regions_of(device)
        .find(|region| region.address <= bus_address && bus_address - region.address < region.size)
}

/// The r3 of the first check that the call fails in the partition's
/// region `region`, or `None` when the call passes them.
///
/// The checks run in this order:
/// 1. the length;
/// 2. the range;
/// 3. the pages.
///
/// Facts: `topic:lv1.device_bus.device_s_dma_map_function`.
pub(super) fn mapping_check_r3(
    request: &HypercallRequest,
    state: &DeviceBusState,
    region: &DmaRegion,
) -> Option<u64> {
    let (lpar_address, bus_address, length) = (request.r(5), request.r(6), request.r(7));
    if length == 0 || length > region.size {
        return Some(DMA_MAP_LENGTH_R3);
    }
    let device = OpenDevice {
        bus: region.bus,
        device: region.device,
    };
    let mappings = state
        .mappings_of(device)
        .filter(|mapping| {
            mapping.bus_address >= region.address
                && mapping.bus_address - region.address < region.size
        })
        .map(|mapping| (mapping.bus_address - region.address, mapping.length));
    if !dma_map_range_free(region.address, region.size, mappings, bus_address, length) {
        return Some(DMA_MAP_BUSY_R3);
    }
    dma_map_alignment_r3(bus_address, lpar_address, length, region.page_shift)
}

/// Maps the memory of a call that passed [`mapping_check_r3`] in
/// `region`.
///
/// Each IOPTE write succeeds when the memory's region has pages of at
/// least the size of an I/O page.
///
/// Facts: `topic:lv1.device_bus.iopte_writes_of_a_dma_map`,
/// `topic:lv1.device_bus.iopte_segment_write_function`,
/// `topic:lv1.device_bus.real_mode_region_pages`,
/// `lv1.memory.allocated_memory_region.8`.
pub(super) fn map_memory(
    request: &HypercallRequest,
    firmware: &str,
    memory: &MemoryState,
    region: &DmaRegion,
) -> HypercallDisposition {
    let (bus, device, lpar_address, bus_address, length, flags) = (
        request.r(3),
        request.r(4),
        request.r(5),
        request.r(6),
        request.r(7),
        request.r(8),
    );
    if flags != GAME_OS_DMA_MAP_FLAGS {
        return OTHER_FLAGS.refusal(request);
    }
    match io_page_fit(firmware, memory, lpar_address, length, region.page_shift) {
        IoPageFit::Fits => {}
        IoPageFit::AboveRegionPage => return lv1_answer(DMA_MAP_IOPTE_R3),
        IoPageFit::OutsideMemory => return OUTSIDE_MEMORY.refusal(request),
        IoPageFit::AboveRealModeMax => return REAL_MODE_PAGE_SIZE.refusal(request),
    }
    let Some(real) = real_of(firmware, memory, lpar_address, length) else {
        return NO_STORAGE.refusal(request);
    };
    let mapping = DmaMapping {
        bus,
        device,
        bus_address,
        lpar_address,
        length,
    };
    let mut answer = HypercallAnswer::lv1_status(zero_extended(LV1_SUCCESS), []);
    answer.push_change(DeviceBusChange::DmaRegionMapped(mapping));
    answer.dma_windows.push(DmaWindowChange::Map(DmaWindow {
        bus,
        device,
        bus_address,
        real,
        length,
    }));
    HypercallDisposition::Answered(answer)
}

/// The answer to a call that maps `mapping` at the real address `real`.
#[cfg(test)]
fn mapped_at(mapping: DmaMapping, real: u64) -> HypercallDisposition {
    let mut answer = HypercallAnswer::lv1_status(0, [0; 7]);
    answer.push_change(DeviceBusChange::DmaRegionMapped(mapping));
    answer.dma_windows.push(DmaWindowChange::Map(DmaWindow {
        bus: mapping.bus,
        device: mapping.device,
        bus_address: mapping.bus_address,
        real,
        length: mapping.length,
    }));
    HypercallDisposition::Answered(answer)
}

/// The real address of `lpar_address` at 4.93 in a test: the address
/// itself in the real mode region, else the same offset from the first
/// region of the allocated storage, which starts at `first`.
#[cfg(test)]
fn test_real(lpar_address: u64, first: u64) -> u64 {
    use crate::group::memory::storage::ALLOCATED_STORAGE_BASE;
    if real_mode_size("4.93").is_some_and(|size| lpar_address < size) {
        lpar_address
    } else {
        ALLOCATED_STORAGE_BASE + (lpar_address - first)
    }
}

#[cfg(test)]
#[path = "tests/dma_map_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/dma_map_slot_devices_tests.rs"]
mod slot_devices_tests;

#[cfg(test)]
#[path = "tests/dma_map_envelope_tests.rs"]
mod envelope_tests;

#[cfg(test)]
#[path = "tests/dma_map_late_boot_tests.rs"]
mod late_boot_tests;
