use super::super::{DeviceBusChange, DmaMapping, DmaRegion, StorageDeviceOpen};
use super::*;
use crate::answer::HypercallAnswer;
use crate::group::memory::region::MemoryRegion;
use cellgov_event::UnitId;
use cellgov_mem::{DmaWindow, DmaWindowChange};
use cellgov_ps3_abi::lv1::call::MAP_DEVICE_DMA_REGION;
use cellgov_time::GuestTicks;

/// The `sc` of the 4.93 kernel's wrapper
/// [OFW-4.93 lv2_kernel a:0x800000000007D6B4].
const KERNEL_SC: u64 = 0x8000_0000_0007_D6B4;

/// The r5 of the kernel's storage device open
/// [OFW-4.93 lv2_kernel a:0x80000000000ac0fc]
/// [OFW-4.93 lv2_kernel a:0x80000000000ac118].
const KERNEL_OPEN_R5: u64 = 0x8000_0000_0000_0000;

/// The flags that the kernel's wrapper builds from a flags word of 0
/// [OFW-4.93 lv2_kernel a:0x800000000007d50c-0x800000000007d5bc].
const KERNEL_FLAGS: u64 = 0xE000_0000_0000_0000;

/// The region that the 4.93 kernel boot's call for device 4 gets.
const KERNEL_REGION: DmaRegion = DmaRegion {
    bus: STORAGE_BUS,
    device: DMA_STORAGE_DEVICE,
    address: 0xC000_0000,
    size: 0x1_0000,
    page_shift: 16,
};

/// The 4.93 kernel boot's call for device 4: one 64 KB page of the real
/// mode region.
const KERNEL_MAPPING: DmaMapping = DmaMapping {
    bus: STORAGE_BUS,
    device: DMA_STORAGE_DEVICE,
    bus_address: 0xC000_0000,
    lpar_address: 0x9A_0000,
    length: 0x1_0000,
};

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
        tick: GuestTicks::new(59_595),
        time_base: 0,
    }
}

/// The kernel's call with the fields that `change` sets.
fn kernel_call(change: impl FnOnce(&mut DmaMapping)) -> HypercallRequest {
    let mut m = KERNEL_MAPPING;
    change(&mut m);
    call(m, KERNEL_FLAGS)
}

fn opened(device: u64) -> DeviceBusState {
    let mut state = DeviceBusState::default();
    state.apply(DeviceBusChange::StorageDeviceOpened(StorageDeviceOpen {
        device,
        r5: KERNEL_OPEN_R5,
    }));
    state
}

fn holding(region: DmaRegion) -> DeviceBusState {
    let mut state = opened(DMA_STORAGE_DEVICE);
    state.apply(DeviceBusChange::DmaRegionAllocated(region));
    state
}

fn map(state: &DeviceBusState, request: &HypercallRequest) -> HypercallDisposition {
    super::super::dma_map::map_region(request, Some("4.93"), state, &MemoryState::default())
}

/// The bus address of page `index` of [`holding_mapped_pages`].
fn page_address(index: u64) -> u64 {
    KERNEL_REGION.address + index * KERNEL_MAPPING.length
}

/// Device 4 with one region of 64 pages of 64 KB, whose first `count`
/// pages each have a mapping of the kernel's memory page.
fn holding_mapped_pages(count: u64) -> DeviceBusState {
    let mut state = holding(DmaRegion {
        size: 0x40_0000,
        ..KERNEL_REGION
    });
    for index in 0..count {
        state.apply(DeviceBusChange::DmaRegionMapped(DmaMapping {
            bus_address: page_address(index),
            ..KERNEL_MAPPING
        }));
    }
    state
}

#[test]
fn the_kernel_call_for_device_4_carries_one_mapping_and_one_window_at_the_call_address() {
    // The console holds this page mapped for device 1 of bus 1, in the
    // capture `lv1_device_dma_mappings`.
    let beside_bus_1 = |mut state: DeviceBusState| {
        state.apply(DeviceBusChange::DmaRegionMapped(DmaMapping {
            bus: 1,
            device: 1,
            bus_address: 0xC080_0000,
            ..KERNEL_MAPPING
        }));
        state
    };
    // At 59 mappings of the partition, lv1's own 4 leave the last of the
    // 64 entries free [OFW-4.93 lv1 a:0x25820C-0x258270]
    // [OFW-4.93 lv1 a:0x255638-0x255644]
    // [OFW-4.93 lv1 a:0x2AC3AC-0x2AC3C4]. A mapping of bus 1 takes no
    // entry of the disk's table.
    let cases = [
        ("0 mappings", holding(KERNEL_REGION), page_address(0)),
        (
            "0 mappings beside bus 1",
            beside_bus_1(holding(KERNEL_REGION)),
            page_address(0),
        ),
        ("1 mapping", holding_mapped_pages(1), page_address(1)),
        ("59 mappings", holding_mapped_pages(59), page_address(59)),
        (
            "59 mappings beside bus 1",
            beside_bus_1(holding_mapped_pages(59)),
            page_address(59),
        ),
    ];
    assert_eq!(cases.len(), 5);
    for (name, state, bus_address) in cases {
        let mapping = DmaMapping {
            bus_address,
            ..KERNEL_MAPPING
        };
        let mut expected = HypercallAnswer::lv1_status(0, [0; 7]);
        expected.push_change(DeviceBusChange::DmaRegionMapped(mapping));
        expected.dma_windows.push(DmaWindowChange::Map(DmaWindow {
            bus: 4,
            device: 4,
            bus_address,
            real: 0x9A_0000,
            length: 0x1_0000,
        }));
        assert_eq!(
            map(&state, &call(mapping, KERNEL_FLAGS)),
            HypercallDisposition::Answered(expected),
            "{name}"
        );
    }
}

#[test]
fn each_failed_check_of_a_bus_4_map_gets_its_status_and_no_change() {
    // The checks run in this order:
    // 1. the lookup [OFW-4.93 lv1 a:0x2364E8-0x236508];
    // 2. the open slot [OFW-4.93 lv1 a:0x23650C-0x236538];
    // 3. the region [OFW-4.93 lv1 a:0x227290-0x2272B8];
    // 4. the length [OFW-4.93 lv1 a:0x2272BC-0x2272CC];
    // 5. the range [OFW-4.93 lv1 a:0x2272D0-0x2272E4];
    // 6. the pages [OFW-4.93 lv1 a:0x22732C-0x227358];
    // 7. the map of the memory.
    //
    // A page above the page of its memory fails the disk's first map. The
    // disk returns that failure and makes no second map
    // [OFW-4.93 lv1 a:0x2580E0-0x2580F4]. r3 then marks no register.
    // Facts: `lv1.device_bus.dma_map_of_storage_device_4.8`.
    let small_pages = MemoryRegion {
        lpar_address: 0x5000_0030_0000,
        size: 0x10_0000,
        page_size_exp: 12,
        unit_id: 0,
        counter: 5,
    };
    let mut memory = MemoryState::default();
    memory.create(small_pages);
    let held = holding(KERNEL_REGION);
    let open = opened(DMA_STORAGE_DEVICE);
    let wide = holding(DmaRegion {
        size: 0x2_0000,
        ..KERNEL_REGION
    });
    let mut mapped = holding(KERNEL_REGION);
    mapped.apply(DeviceBusChange::DmaRegionMapped(KERNEL_MAPPING));
    let cases = [
        (&open, kernel_call(|m| m.device = 7), 0x0000_0002_FFFF_FFFA),
        (
            &open,
            kernel_call(|m| m.device = u64::MAX - 1),
            0x0000_0002_FFFF_FFFA,
        ),
        (&opened(3), kernel_call(|_| {}), 0x0000_0000_FFFF_FFF5),
        (&open, kernel_call(|_| {}), 0x0000_0008_FFFF_FFFA),
        (
            &held,
            kernel_call(|m| (m.bus_address, m.length) = (0xC001_0000, 0)),
            0x0000_0008_FFFF_FFFA,
        ),
        (
            &held,
            kernel_call(|m| m.bus_address = 0x9FFF_0000),
            0x0000_0008_FFFF_FFFA,
        ),
        (&held, kernel_call(|m| m.length = 0), 0x0000_0010_FFFF_FFEF),
        (
            &held,
            kernel_call(|m| (m.bus_address, m.length) = (0xC000_1000, 0x1_0001)),
            0x0000_0010_FFFF_FFEF,
        ),
        (
            &held,
            kernel_call(|m| m.bus_address = 0xC000_1000),
            0x0000_0008_FFFF_FFF7,
        ),
        (&mapped, kernel_call(|_| {}), 0x0000_0008_FFFF_FFF7),
        (
            &wide,
            kernel_call(|m| m.bus_address = 0xC000_1000),
            0x0000_0008_FFFF_FFEF,
        ),
        (
            &held,
            kernel_call(|m| m.lpar_address = 0x9A_1000),
            0x0000_0004_FFFF_FFEF,
        ),
        (
            &held,
            kernel_call(|m| m.length = 0x1000),
            0x0000_0010_FFFF_FFEF,
        ),
        (
            &held,
            kernel_call(|m| m.lpar_address = small_pages.lpar_address),
            0x0000_0000_FFFF_FFEF,
        ),
    ];
    assert_eq!(cases.len(), 14);
    for (state, call, r3) in cases {
        assert_eq!(
            super::super::dma_map::map_region(&call, Some("4.93"), state, &memory),
            HypercallDisposition::Answered(HypercallAnswer::lv1_status(r3, [0; 7])),
            "{:X?}",
            call.inputs
        );
    }
}

#[test]
fn a_bus_4_map_whose_answer_no_read_gives_is_a_refusal() {
    let held = holding(KERNEL_REGION);
    let full = holding_mapped_pages(60);
    let mut cases = vec![
        (
            &full,
            kernel_call(|m| m.bus_address = page_address(60)),
            FULL_MAPPING_TABLE,
        ),
        (
            &held,
            kernel_call(|m| m.bus_address = 0xA000_0000),
            LV1_STORAGE_REGION,
        ),
        (
            &held,
            kernel_call(|m| m.bus_address = 0xBFFF_FFFF),
            LV1_STORAGE_REGION,
        ),
    ];
    for device in [0, 1, 2, 3, 5, 6, u64::MAX] {
        cases.push((
            &held,
            kernel_call(|m| m.device = device),
            OTHER_STORAGE_DEVICE,
        ));
    }
    assert_eq!(cases.len(), 10);
    for (state, call, refusal) in cases {
        assert_eq!(
            map(state, &call),
            refusal.refusal(&call),
            "{:X?}",
            call.inputs
        );
    }
}
