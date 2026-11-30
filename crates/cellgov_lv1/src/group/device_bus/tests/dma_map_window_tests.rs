use super::*;
use crate::group::memory::storage::{ALLOCATED_STORAGE_BASE, ALLOCATED_STORAGE_BYTES};

/// The DMA window changes of the answer to `disposition`.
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
