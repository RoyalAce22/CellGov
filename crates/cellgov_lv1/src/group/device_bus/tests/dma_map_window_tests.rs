use super::*;
use crate::group::memory::storage::{ALLOCATED_STORAGE_BASE, ALLOCATED_STORAGE_BYTES};

fn windows(disposition: &HypercallDisposition) -> Vec<DmaWindowChange> {
    match disposition {
        HypercallDisposition::Answered(answer) => answer.dma_windows.clone(),
        HypercallDisposition::Refused(r) => panic!("refused: {r:?}"),
    }
}

/// The captured page of device 1 at `bus_address`.
fn device_1_page(bus_address: u64) -> DmaMapping {
    slot_device_pages()
        .into_iter()
        .find(|m| m.device == 1 && m.bus_address == bus_address)
        .expect("a captured page of device 1")
}

#[test]
fn a_page_in_an_allocated_region_gets_the_window_at_the_same_offset_in_its_storage() {
    let page = device_1_page(0xC008_0000);
    assert_eq!(page.lpar_address, 0x5000_0032_0000);
    let window = DmaWindow {
        bus: 1,
        device: 1,
        bus_address: 0xC008_0000,
        real: ALLOCATED_STORAGE_BASE + 0x2_0000,
        length: page.length,
    };
    assert_eq!(
        windows(&map(&slot_devices_allocated(), page)),
        [DmaWindowChange::Map(window)]
    );
}

#[test]
fn a_page_in_the_real_mode_region_gets_the_window_at_its_own_address() {
    let page = device_1_page(0xC00E_0000);
    assert_eq!(page.lpar_address, 0x90_0000);
    let window = DmaWindow {
        bus: 1,
        device: 1,
        bus_address: 0xC00E_0000,
        real: 0x90_0000,
        length: page.length,
    };
    assert_eq!(
        windows(&map(&slot_devices_allocated(), page)),
        [DmaWindowChange::Map(window)]
    );
}

#[test]
fn a_page_in_an_allocated_region_with_no_storage_is_the_no_storage_refusal() {
    let page = device_1_page(0xC008_0000);
    let mut memory = MemoryState::default();
    memory.create(MemoryRegion {
        size: ALLOCATED_STORAGE_BYTES + 0x10_0000,
        ..PAGE_MEMORY
    });
    assert_eq!(memory.storage_of(&memory.regions()[0]), None);
    let request = call(page);
    assert_eq!(
        map_region(&request, Some("4.93"), &slot_devices_allocated(), &memory),
        NO_STORAGE.refusal(&request)
    );
}

/// The real address of a range that one memory region holds, or `None` when
/// CellGov holds no storage for it.
fn real_of(
    firmware: &str,
    memory: &MemoryState,
    lpar_address: u64,
    length: u64,
) -> Result<Option<u64>, IoPageMisfit> {
    let parts = memory_parts(firmware, memory, lpar_address, length, 12)?;
    let [part] = parts[..] else {
        panic!("{lpar_address:#x} {length:#x}: {parts:X?}");
    };
    assert_eq!((part.lpar_address, part.length), (lpar_address, length));
    Ok(part.real)
}

#[test]
fn a_range_in_the_real_mode_region_has_its_own_address_as_real_address_up_to_the_region_end() {
    let rm_size = real_mode_size("4.93").expect("the 4.93 real mode size");
    let memory = MemoryState::default();
    assert_eq!(
        real_of("4.93", &memory, rm_size - 0x1000, 0x1000),
        Ok(Some(rm_size - 0x1000))
    );
    assert_eq!(real_of("4.93", &memory, 0, 0x1000), Ok(Some(0)));
    let outside = Err(IoPageMisfit::OutsideMemory);
    assert_eq!(real_of("4.93", &memory, rm_size - 0x1000, 0x1001), outside);
    assert_eq!(real_of("4.93", &memory, rm_size, 0x1000), outside);
    assert_eq!(real_of("4.93", &memory, u64::MAX, 2), outside);
}

#[test]
fn a_range_in_an_allocated_region_has_the_offset_in_that_regions_own_storage() {
    let first = PAGE_MEMORY;
    let second = MemoryRegion {
        lpar_address: 0x6000_0000_0000,
        size: 0x20_0000,
        counter: 6,
        ..PAGE_MEMORY
    };
    let mut memory = MemoryState::default();
    memory.create(first);
    memory.create(second);
    let first_storage = ALLOCATED_STORAGE_BASE;
    let second_storage = ALLOCATED_STORAGE_BASE + first.size;
    assert_eq!(memory.storage_of(&memory.regions()[0]), Some(first_storage));
    assert_eq!(
        memory.storage_of(&memory.regions()[1]),
        Some(second_storage)
    );
    let real = |lpar_address, length| real_of("4.93", &memory, lpar_address, length);
    assert_eq!(real(first.lpar_address, 0x1000), Ok(Some(first_storage)));
    assert_eq!(
        real(first.lpar_address + 0xF_F000, 0x1000),
        Ok(Some(first_storage + 0xF_F000))
    );
    let outside = Err(IoPageMisfit::OutsideMemory);
    assert_eq!(real(first.lpar_address + 0xF_F000, 0x1001), outside);
    assert_eq!(real(first.lpar_address - 0x1000, 0x1000), outside);
    assert_eq!(
        real(second.lpar_address + 0x1_0000, 0x1000),
        Ok(Some(second_storage + 0x1_0000))
    );
    assert_eq!(
        real(second.lpar_address + 0x1F_F000, 0x1000),
        Ok(Some(second_storage + 0x1F_F000))
    );
}
