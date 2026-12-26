use super::*;
use crate::group::memory::region::MemoryRegion;
use crate::DmaRegion;
use cellgov_event::UnitId;
use cellgov_ps3_abi::lv1::device_bus::{
    GameOsDmaMapping, GAME_OS_DMA_MAPPINGS, GAME_OS_DMA_MAP_FLAGS, GAME_OS_DMA_REGIONS,
};
use cellgov_time::GuestTicks;

/// The `sc` of the 4.93 kernel's wrapper
/// [OFW-4.93 lv2_kernel a:0x800000000007D6B4].
const KERNEL_SC: u64 = 0x8000_0000_0007_D6B4;

/// A region of partition memory that holds the kernel's pages above the
/// real mode region.
const PAGE_MEMORY: MemoryRegion = MemoryRegion {
    lpar_address: 0x5000_0030_0000,
    size: 0x10_0000,
    page_size_exp: 16,
    unit_id: 0,
    counter: 5,
};

/// The logical partition address of device 1's first captured page in
/// its region at 0xC0080000, from the capture `lv1_device_dma_mappings`.
const CAPTURED_LPAR: u64 = 0x5000_0032_0000;

/// The length of each captured page of devices 1 and 2.
const CAPTURED_PAGE: u64 = 0x1_0000;

fn mapping(row: &GameOsDmaMapping) -> DmaMapping {
    DmaMapping {
        bus: row.bus,
        device: row.device,
        bus_address: row.bus_address,
        lpar_address: row.lpar_address,
        length: row.length,
    }
}

fn call(m: DmaMapping, flags: u64) -> HypercallRequest {
    let mut inputs = [0; 8];
    inputs[..6].copy_from_slice(&[
        m.bus,
        m.device,
        m.lpar_address,
        m.bus_address,
        m.length,
        flags,
    ]);
    HypercallRequest {
        unit: UnitId::new(1),
        number: MAP_DEVICE_DMA_REGION,
        inputs,
        pc: KERNEL_SC,
        lr: 0,
        thread: Some(1),
        problem_state: false,
        tick: GuestTicks::new(40_737),
        time_base: 0,
    }
}

/// The state with devices 0, 1 and 2 open and each captured region of the
/// kernel's boot held.
fn allocated() -> DeviceBusState {
    let mut state = DeviceBusState::default();
    for device in [0, 1, 2] {
        state.apply(DeviceBusChange::Opened(OpenDevice { bus: 1, device }));
    }
    for row in GAME_OS_DMA_REGIONS
        .iter()
        .filter(|row| row.firmware == "4.93")
    {
        state.apply(DeviceBusChange::DmaRegionAllocated(DmaRegion {
            bus: row.bus,
            device: row.device,
            address: row.address,
            size: row.size,
            page_shift: row.page_shift,
        }));
    }
    state
}

fn memory() -> MemoryState {
    let mut memory = MemoryState::default();
    memory.create(PAGE_MEMORY);
    memory
}

fn map(state: &DeviceBusState, request: &HypercallRequest) -> HypercallDisposition {
    map_region(request, Some("4.93"), state, &memory())
}

fn mapped_answer(mapping: DmaMapping) -> HypercallDisposition {
    mapped_at(
        mapping,
        test_real(mapping.lpar_address, PAGE_MEMORY.lpar_address),
    )
}

#[test]
fn each_captured_mapping_of_devices_0_1_and_2_maps_in_the_order_of_the_rows() {
    // The capture `lv1_device_dma_map` holds device 0's one mapping, and the
    // capture `lv1_device_dma_mappings` holds the 20 mappings of devices 1
    // and 2.
    let rows: Vec<_> = GAME_OS_DMA_MAPPINGS
        .iter()
        .filter(|row| row.firmware == "4.93")
        .collect();
    assert_eq!(rows.len(), 21);
    let mut state = allocated();
    for row in rows {
        let m = mapping(row);
        assert_eq!(
            map(&state, &call(m, GAME_OS_DMA_MAP_FLAGS)),
            mapped_answer(m),
            "{row:?}"
        );
        state.apply(DeviceBusChange::DmaRegionMapped(m));
    }
    assert_eq!(state.dma_mappings().count(), 21);
}

#[test]
fn a_call_that_no_capture_shows_maps_unless_its_io_page_is_above_the_memory_page() {
    // lv1's IOPTE write passes for an I/O page not above the memory's page.
    // For a larger I/O page, the write fails and the device's entry at +136
    // returns -17 [OFW-4.93 lv1 a:0x2271AC-0x2271E0]. lv1 cleared the mark
    // before the write [OFW-4.93 lv1 a:0x227354-0x22735C].
    //
    // Facts: `topic:lv1.device_bus.iopte_writes_of_a_dma_map`,
    // `topic:lv1.device_bus.iopte_write_function`,
    // `lv1.memory.allocated_memory_region.8`.
    let page = |device, bus_address, lpar_address, length| DmaMapping {
        bus: 1,
        device,
        bus_address,
        lpar_address,
        length,
    };
    // `None` maps the call; `Some` is the status of a call that does not.
    let calls = [
        (page(0, 0xC000_0000, 0x90_0000, 0x10_0000), None),
        (page(1, 0xC008_0000, CAPTURED_LPAR, 2 * CAPTURED_PAGE), None),
        (
            page(1, 0xC008_0000, CAPTURED_LPAR + 0x6_0000, CAPTURED_PAGE),
            None,
        ),
        (page(1, 0xD000_0000, 0x80_0000, 0x10_0000), None),
        (
            page(1, 0xD000_0000, PAGE_MEMORY.lpar_address, 0x10_0000),
            Some(0x0000_0000_FFFF_FFEF),
        ),
        (page(1, 0xE000_0000, CAPTURED_LPAR, CAPTURED_PAGE), None),
        (page(2, 0xC080_0000, CAPTURED_LPAR, CAPTURED_PAGE), None),
        (page(2, 0xE000_0000, CAPTURED_LPAR + 0x1000, 0x1000), None),
    ];
    assert_eq!(calls.len(), 8);
    assert_eq!(PAGE_MEMORY.page_size_exp, 16);
    for (m, status) in calls {
        let captured = GAME_OS_DMA_MAPPINGS.iter().any(|row| mapping(row) == m);
        assert!(!captured, "{m:X?}");
        assert_eq!(
            map(&allocated(), &call(m, GAME_OS_DMA_MAP_FLAGS)),
            status.map_or_else(|| mapped_answer(m), lv1_answer),
            "{m:X?}"
        );
    }
}

#[test]
fn a_real_mode_call_with_16_mb_pages_is_a_refusal() {
    let mut state = allocated();
    state.apply(DeviceBusChange::DmaRegionAllocated(DmaRegion {
        bus: 1,
        device: 1,
        address: 0xF000_0000,
        size: 0x100_0000,
        page_shift: 24,
    }));
    let m = DmaMapping {
        bus: 1,
        device: 1,
        bus_address: 0xF000_0000,
        lpar_address: 0,
        length: 0x100_0000,
    };
    let request = call(m, GAME_OS_DMA_MAP_FLAGS);
    assert_eq!(map(&state, &request), REAL_MODE_PAGE_SIZE.refusal(&request));
}

#[test]
fn a_captured_call_of_each_device_with_other_allowed_flags_is_a_refusal() {
    let flags = [
        0,
        0x4000_0000_0000_0000,
        0x8000_0000_0000_0000,
        0xE000_0000_0000_0800,
        DMA_MAP_FLAGS_MASK,
    ];
    let mut checked = 0;
    for device in [0, 1, 2] {
        let row = GAME_OS_DMA_MAPPINGS
            .iter()
            .find(|row| row.firmware == "4.93" && row.device == device)
            .unwrap_or_else(|| panic!("a 4.93 row of device {device}"));
        for flags in flags {
            assert_eq!(flags & !DMA_MAP_FLAGS_MASK, 0, "lv1's flags check passes");
            assert_ne!(flags, GAME_OS_DMA_MAP_FLAGS);
            let request = call(mapping(row), flags);
            assert_eq!(
                map(&allocated(), &request),
                OTHER_FLAGS.refusal(&request),
                "{row:?} {flags:#x}"
            );
            checked += 1;
        }
    }
    assert_eq!(checked, 15);
}
