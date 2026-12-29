//! A DMA mapping that runs from one memory region into the next, from the
//! map to the unmap.

use super::super::dma_unmap::unmap_region;
use super::super::{DmaRegion, StorageDeviceOpen};
use super::*;
use crate::group::memory::region::MemoryRegion;
use crate::group::memory::storage::{ALLOCATED_STORAGE_BASE, ALLOCATED_STORAGE_BYTES};
use cellgov_event::UnitId;
use cellgov_mem::GuestMemory;
use cellgov_ps3_abi::lv1::call::UNMAP_DEVICE_DMA_REGION;
use cellgov_time::GuestTicks;

/// A memory region of 1 MB with pages of 64 KB, at the address that lv1
/// gives the counter value 3.
const FIRST: MemoryRegion = MemoryRegion {
    lpar_address: 0x5000_0030_0000,
    size: 0x10_0000,
    page_size_exp: 16,
    unit_id: 0,
    counter: 3,
};

/// The region of the next counter value, which starts where [`FIRST`]
/// ends.
const SECOND: MemoryRegion = MemoryRegion {
    lpar_address: 0x5000_0040_0000,
    counter: 4,
    ..FIRST
};

/// The last I/O page of [`FIRST`] and the first of [`SECOND`].
fn mapping(bus: u64, device: u64) -> DmaMapping {
    DmaMapping {
        bus,
        device,
        bus_address: 0xC001_0000,
        lpar_address: 0x5000_003F_0000,
        length: 0x2_0000,
    }
}

fn request(number: u64, registers: &[u64]) -> HypercallRequest {
    let mut inputs = [0; 8];
    inputs[..registers.len()].copy_from_slice(registers);
    HypercallRequest {
        unit: UnitId::new(1),
        number,
        inputs,
        pc: 0,
        lr: 0,
        thread: Some(1),
        problem_state: false,
        tick: GuestTicks::ZERO,
        time_base: 0,
    }
}

fn map_call(m: DmaMapping) -> HypercallRequest {
    request(
        MAP_DEVICE_DMA_REGION,
        &[
            m.bus,
            m.device,
            m.lpar_address,
            m.bus_address,
            m.length,
            GAME_OS_DMA_MAP_FLAGS,
        ],
    )
}

/// The state with the device open and a DMA region of 64 KB pages.
fn holding_region(bus: u64, device: u64) -> DeviceBusState {
    let mut state = DeviceBusState::default();
    state.apply(if bus == STORAGE_BUS {
        DeviceBusChange::StorageDeviceOpened(StorageDeviceOpen { device, r5: 0 })
    } else {
        DeviceBusChange::Opened(OpenDevice { bus, device })
    });
    state.apply(DeviceBusChange::DmaRegionAllocated(DmaRegion {
        bus,
        device,
        address: 0xC000_0000,
        size: 0x10_0000,
        page_shift: 16,
    }));
    state
}

/// The memory after the hypervisor creates `regions` in order.
fn memory(regions: &[MemoryRegion]) -> MemoryState {
    let mut memory = MemoryState::default();
    for &region in regions {
        memory.create(region);
    }
    memory
}

fn answered(disposition: HypercallDisposition) -> HypercallAnswer {
    match disposition {
        HypercallDisposition::Answered(answer) => answer,
        HypercallDisposition::Refused(refusal) => panic!("refused: {refusal:?}"),
    }
}

#[test]
fn a_mapping_over_two_regions_has_a_window_in_the_storage_of_each_until_its_unmap() {
    // The IOPTE write of each page finds the memory region of the partition
    // that holds the page's address [OFW-4.93 lv1 a:0x2D62C8-0x2D62D4].
    //
    // The test creates the second region first, so its storage is the lower
    // one. No one window can then map both pages.
    let memory = memory(&[SECOND, FIRST]);
    let devices = [(1, 0), (1, 1), (1, 2), (STORAGE_BUS, 4)];
    for (bus, device) in devices {
        let m = mapping(bus, device);
        let mut state = holding_region(bus, device);
        let window = |bus_address, real| DmaWindow {
            bus,
            device,
            bus_address,
            real,
            length: 0x1_0000,
        };
        let windows = [
            window(0xC001_0000, ALLOCATED_STORAGE_BASE + 0x1F_0000),
            window(0xC002_0000, ALLOCATED_STORAGE_BASE),
        ];
        let mut expected = HypercallAnswer::lv1_status(0, [0; 7]);
        expected.push_change(DeviceBusChange::DmaRegionMapped(m));
        expected
            .dma_windows
            .extend(windows.map(DmaWindowChange::Map));
        let map = answered(map_region(&map_call(m), Some("4.93"), &state, &memory));
        assert_eq!(map, expected, "bus {bus} device {device}");

        // A window past the mapping stays through the unmap.
        let kept = window(0xC003_0000, 0x1000);
        let mut storage = GuestMemory::new(0);
        for change in map
            .dma_windows
            .into_iter()
            .chain([DmaWindowChange::Map(kept)])
        {
            storage
                .apply_dma_window_change(change)
                .expect("the window maps");
        }
        assert_eq!(storage.dma_windows().count(), 3);
        state.apply(DeviceBusChange::DmaRegionMapped(m));
        let unmap = request(
            UNMAP_DEVICE_DMA_REGION,
            &[bus, device, m.bus_address, m.length],
        );
        let unmap = answered(unmap_region(&unmap, Some("4.93"), &state, &|_| false));
        assert_eq!(unmap.r3, 0, "bus {bus} device {device}");
        for change in unmap.dma_windows {
            storage
                .apply_dma_window_change(change)
                .expect("the windows leave");
        }
        assert_eq!(storage.dma_windows().copied().collect::<Vec<_>>(), [kept]);
    }
}

#[test]
fn a_mapping_that_fails_past_its_first_region_is_a_refusal_and_in_its_first_lv1s_status() {
    // lv1 writes the IOPTE of each page in order. The first failed write
    // ends the call with -17, and no step clears the entries before it
    // [OFW-4.93 lv1 a:0x227174-0x2271E0] [OFW-4.93 lv1 a:0x227C74-0x227C98].
    let small = |region| MemoryRegion {
        page_size_exp: 12,
        ..region
    };
    // `None` is lv1's status, with no change of the state.
    let cases = [
        (memory(&[small(FIRST), SECOND]), None),
        (memory(&[FIRST, small(SECOND)]), Some(KEPT_IOPTES)),
        (memory(&[FIRST]), Some(OUTSIDE_MEMORY)),
        (
            memory(&[
                FIRST,
                MemoryRegion {
                    size: ALLOCATED_STORAGE_BYTES,
                    ..SECOND
                },
            ]),
            Some(NO_STORAGE),
        ),
    ];
    assert_eq!(cases.len(), 4);
    let call = map_call(mapping(1, 1));
    for (memory, refusal) in cases {
        assert_eq!(
            map_region(&call, Some("4.93"), &holding_region(1, 1), &memory),
            refusal.map_or_else(
                || lv1_answer(0x0000_0000_FFFF_FFEF),
                |refusal| refusal.refusal(&call)
            ),
            "{:X?}",
            memory.regions()
        );
    }
}
