use super::super::{GpuChange, GpuContext};
use super::*;
use crate::group::device_bus::IoPageTableEntry;
use crate::MemoryRegion;

/// A region of 4 MB with pages of 1 MB.
const REGION: u64 = 0x5000_0010_0000;

const READ_WRITE: u64 = 0xE000_0000_0000_0000;
const WRITE_ONLY: u64 = 0x8000_0000_0000_0000;

fn memory() -> MemoryState {
    let mut memory = MemoryState::default();
    for (counter, lpar_address) in [(1, REGION - 0x40_0000), (2, REGION)] {
        memory.create(MemoryRegion {
            lpar_address,
            size: 0x40_0000,
            page_size_exp: 20,
            unit_id: 0,
            counter,
        });
    }
    memory
}

/// Three contexts. Page 1 and page 2 of the window of the first one show the
/// third and the second megabyte of the region. Its page 3 has no read
/// right, and its page 4 shows an address outside each region. Page 1 of the
/// second window shows the fourth megabyte. The third context has a window of
/// 512 MB with pages of 64 KB. Page 1 of the second half of that window shows
/// the second 64 KB of the region.
fn contexts() -> GpuState {
    let mut state = GpuState::default();
    for (slot, system_mode) in [(0, 0x820), (1, 0x820), (2, 0xC22)] {
        state.apply(GpuChange::ContextAllocated {
            slot,
            context: GpuContext {
                memory_slot: 0,
                system_mode,
            },
        });
    }
    for (segment, page, lpar_address, flags) in [
        (8, 1, REGION + 0x20_0000, READ_WRITE),
        (8, 2, REGION + 0x10_0000, IOPTE_PP_READ),
        (8, 3, REGION, WRITE_ONLY),
        (8, 4, REGION + 0x40_0000, READ_WRITE),
        (9, 1, REGION + 0x30_0000, READ_WRITE),
        (13, 1, REGION + 0x1_0000, READ_WRITE),
    ] {
        state.apply(GpuChange::IoPageMapped(IoPageTableEntry {
            page: IoPage { segment, page },
            lpar_address,
            io_id: 1,
            flags,
        }));
    }
    state
}

#[test]
fn the_gpu_reads_the_storage_of_the_page_that_the_io_window_maps() {
    let memory = memory();
    let region = memory.storage_of(&memory.regions()[1]).expect("storage");
    let state = contexts();
    let rows = [
        (0, 0x10_0000, Ok(region + 0x20_0000)),
        (0, 0x1F_FFFC, Ok(region + 0x2F_FFFC)),
        (0, 0x20_0004, Ok(region + 0x10_0004)),
        (1, 0x10_0004, Ok(region + 0x30_0004)),
        (0, 0, Err(GpuIoError::NoPage)),
        (0, 0x30_0000, Err(GpuIoError::NoReadRight)),
        (0, 0x40_0000, Err(GpuIoError::NoStorage)),
        (0, 0x0FFF_FFFC, Err(GpuIoError::NoPage)),
        (0, 0x1000_0000, Err(GpuIoError::OutsideWindow)),
        (2, 0x1001_FFFC, Ok(region + 0x1_FFFC)),
        (2, 0x1002_0000, Err(GpuIoError::NoPage)),
        (2, 0x2000_0000, Err(GpuIoError::OutsideWindow)),
        (3, 0x10_0000, Err(GpuIoError::NoContext)),
    ];
    for (slot, offset, expected) in rows {
        let found = state.io_read_real(slot, offset, &memory);
        assert_eq!(found, expected, "slot {slot}, offset {offset:#x}");
    }
}

#[test]
fn the_labels_belong_to_a_context_and_device_8_to_all() {
    let rows = [
        (0, GpuSemaphoreArea::Labels, 0x280_8FE0_0000),
        (2, GpuSemaphoreArea::Labels, 0x280_8FE2_0000),
        (0, GpuSemaphoreArea::Device8, 0x280_8FF1_0000),
        (2, GpuSemaphoreArea::Device8, 0x280_8FF1_0000),
    ];
    for (slot, area, expected) in rows {
        assert_eq!(gpu_semaphores_real(slot, area), Some(expected));
    }
}
