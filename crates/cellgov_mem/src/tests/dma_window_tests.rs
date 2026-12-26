use super::*;
use crate::{GuestAddr, PageSize, Region, StagedWrite, StagingMemory};

const SPAN: (u64, u64) = (0x240_0381_0000, 0x1_0000);
const WORD: u64 = SPAN.0 + 0x10;

const WINDOW: DmaWindow = DmaWindow {
    bus: 1,
    device: 1,
    bus_address: 0xC000_0000,
    real: 0x1000,
    length: 0x1000,
};

/// The bus address of the word that the tests write, and its value.
const DATA_BUS: u64 = WINDOW.bus_address + 0x100;
const DATA: u32 = 0x1234_5678;

fn range(addr: u64, len: u64) -> ByteRange {
    ByteRange::new(GuestAddr::new(addr), len).unwrap()
}

/// A memory of 0x4000 bytes with `DATA` at real `WINDOW.real + 0x100`.
fn memory() -> GuestMemory {
    let mut mem =
        GuestMemory::from_regions(vec![Region::new(0, 0x4000, "main", PageSize::Page4K)]).unwrap();
    mem.apply_commit(range(WINDOW.real + 0x100, 4), &DATA.to_be_bytes())
        .unwrap();
    mem
}

#[test]
fn a_word_reads_through_the_window_of_its_device_at_the_mapped_real_address() {
    let mut mem = memory();
    assert_eq!(mem.dma_view().read_be_u32(1, 1, DATA_BUS), None);
    mem.apply_dma_window_change(DmaWindowChange::Map(WINDOW))
        .unwrap();
    assert_eq!(mem.dma_view().read_be_u32(1, 1, DATA_BUS), Some(DATA));
    assert_eq!(mem.dma_view().read_be_u32(1, 2, DATA_BUS), None);
    assert_eq!(mem.dma_view().read_be_u32(2, 1, DATA_BUS), None);
    assert_eq!(mem.dma_windows().copied().collect::<Vec<_>>(), [WINDOW]);
    assert_eq!(
        mem.dma_view().real_address(1, 1, DATA_BUS),
        Some(WINDOW.real + 0x100)
    );
    assert_eq!(mem.dma_view().real_address(1, 2, DATA_BUS), None);
}

#[test]
fn a_word_that_no_window_holds_in_full_reads_nothing() {
    let mut mem = memory();
    mem.apply_dma_window_change(DmaWindowChange::Map(WINDOW))
        .unwrap();
    let end = WINDOW.bus_address + WINDOW.length;
    let view = mem.dma_view();
    assert_eq!(view.read_be_u32(1, 1, end - 4), Some(0));
    assert_eq!(view.read_be_u32(1, 1, end - 2), None);
    assert_eq!(view.read_be_u32(1, 1, end), None);
    assert_eq!(view.read_be_u32(1, 1, WINDOW.bus_address - 4), None);
}

#[test]
fn a_window_whose_real_range_no_read_write_region_holds_reads_nothing() {
    let mut mem = memory();
    mem.apply_dma_window_change(DmaWindowChange::Map(DmaWindow {
        real: 0x8000,
        ..WINDOW
    }))
    .unwrap();
    assert_eq!(mem.dma_view().read_be_u32(1, 1, DATA_BUS), None);
}

#[test]
fn a_window_whose_real_range_lies_in_a_reserved_region_reads_nothing() {
    let mut mem = GuestMemory::from_regions(vec![
        Region::new(0, 0x4000, "main", PageSize::Page4K),
        Region::with_access(
            0x4000,
            0x1000,
            "reserved",
            PageSize::Page4K,
            RegionAccess::ReservedZeroReadable,
        ),
    ])
    .unwrap();
    let reserved = DmaWindow {
        real: 0x4000,
        ..WINDOW
    };
    let readable = DmaWindow {
        bus_address: 0xC001_0000,
        ..WINDOW
    };
    mem.apply_dma_window_change(DmaWindowChange::Map(reserved))
        .unwrap();
    mem.apply_dma_window_change(DmaWindowChange::Map(readable))
        .unwrap();
    assert_eq!(
        mem.dma_view().read_be_u32(1, 1, readable.bus_address),
        Some(0)
    );
    assert_eq!(mem.dma_view().read_be_u32(1, 1, reserved.bus_address), None);
}

#[test]
fn a_map_replaces_the_window_at_its_bus_address_of_its_device_and_no_other() {
    let moved = DmaWindow {
        real: 0x2000,
        length: 0x800,
        ..WINDOW
    };
    let other_address = DmaWindow {
        bus_address: 0xC001_0000,
        ..WINDOW
    };
    let other_device = DmaWindow {
        device: 2,
        ..WINDOW
    };
    let mut mem = memory();
    for window in [WINDOW, other_address, other_device, moved] {
        mem.apply_dma_window_change(DmaWindowChange::Map(window))
            .unwrap();
    }
    assert_eq!(
        mem.dma_windows().copied().collect::<Vec<_>>(),
        [moved, other_address, other_device]
    );
}

#[test]
fn an_unmap_removes_each_window_that_starts_in_its_range_and_a_close_each_of_the_device() {
    let at = |bus_address| DmaWindow {
        bus_address,
        ..WINDOW
    };
    // `below` runs into the range and `next` runs past its end, because
    // only the start of a window decides whether the unmap removes it.
    let below = DmaWindow {
        length: 0x1080,
        ..at(WINDOW.bus_address - 0x1000)
    };
    let next = DmaWindow {
        length: 0x2000,
        ..at(WINDOW.bus_address + 0x1000)
    };
    let past = at(WINDOW.bus_address + 0x2000);
    let mut mem = memory();
    for window in [below, WINDOW, next, past] {
        mem.apply_dma_window_change(DmaWindowChange::Map(window))
            .unwrap();
    }
    let unmap = |device| DmaWindowChange::Unmap {
        bus: 1,
        device,
        bus_address: WINDOW.bus_address,
        length: 0x2000,
    };
    mem.apply_dma_window_change(unmap(2)).unwrap();
    assert_eq!(mem.dma_windows().count(), 4);
    mem.apply_dma_window_change(unmap(1)).unwrap();
    assert_eq!(
        mem.dma_windows().copied().collect::<Vec<_>>(),
        [below, past]
    );
    assert_eq!(mem.dma_view().read_be_u32(1, 1, DATA_BUS), None);
    mem.apply_dma_window_change(DmaWindowChange::Map(WINDOW))
        .unwrap();
    mem.apply_dma_window_change(DmaWindowChange::Close { bus: 1, device: 1 })
        .unwrap();
    assert_eq!(mem.dma_windows().count(), 0);
}

#[test]
fn the_content_hash_covers_each_field_of_the_windows_and_no_window_adds_nothing() {
    let mut mem = memory();
    let none = mem.content_hash();
    mem.apply_dma_window_change(DmaWindowChange::Map(WINDOW))
        .unwrap();
    let mapped = mem.content_hash();
    assert_ne!(mapped, none);
    assert_eq!(mapped, mem.content_hash_from_scratch());
    let fields = [
        DmaWindow { bus: 2, ..WINDOW },
        DmaWindow {
            device: 2,
            ..WINDOW
        },
        DmaWindow {
            bus_address: 0xC001_0000,
            ..WINDOW
        },
        DmaWindow {
            real: 0x2000,
            ..WINDOW
        },
        DmaWindow {
            length: 0x2000,
            ..WINDOW
        },
    ];
    assert_eq!(fields.len(), 5);
    for window in fields {
        let mut changed = memory();
        changed
            .apply_dma_window_change(DmaWindowChange::Map(window))
            .unwrap();
        assert_ne!(changed.content_hash(), mapped, "{window:?}");
    }
    mem.apply_dma_window_change(DmaWindowChange::Close { bus: 1, device: 1 })
        .unwrap();
    assert_eq!(mem.content_hash(), none);
}

#[test]
fn a_reset_for_reuse_removes_every_window() {
    let mut mem = memory();
    mem.apply_dma_window_change(DmaWindowChange::Map(WINDOW))
        .unwrap();
    mem.reset_for_reuse();
    assert_eq!(mem.dma_windows().count(), 0);
}

#[test]
fn a_reset_for_reuse_restarts_the_generations_of_the_next_windows() {
    let generation = |mem: &GuestMemory| {
        mem.dma_view()
            .window_generation(1, 1, WINDOW.bus_address)
            .unwrap()
            .1
    };
    let mut mem = memory();
    mem.apply_dma_window_change(DmaWindowChange::Map(WINDOW))
        .unwrap();
    let first = generation(&mem);
    mem.apply_dma_window_change(DmaWindowChange::Map(WINDOW))
        .unwrap();
    assert_ne!(generation(&mem), first);
    mem.reset_for_reuse();
    mem.apply_dma_window_change(DmaWindowChange::Map(WINDOW))
        .unwrap();
    assert_eq!(generation(&mem), first);
}

/// A rule that takes a store only when the device's word at `DATA_BUS`
/// holds the stored value.
fn take_device_word(
    words: &mut [RegisterWord],
    index: usize,
    store: RegisterStore,
    dma: DmaView<'_>,
) -> bool {
    if dma.read_be_u32(1, 1, DATA_BUS) != Some(store.value) {
        return false;
    }
    words[index] = RegisterWord::known(store.value);
    true
}

fn register_memory() -> GuestMemory {
    let mut mem = memory();
    mem.declare_unmodelled(SPAN.0, SPAN.1).unwrap();
    mem.declare_registers(&[(WORD, RegisterWord::UNKNOWN)], take_device_word)
        .unwrap();
    mem
}

#[test]
fn a_register_rule_reads_the_device_memory_through_the_windows() {
    let mut mem = register_memory();
    assert!(!mem.register_store_accepted(WORD, DATA, 0x100));
    mem.apply_dma_window_change(DmaWindowChange::Map(WINDOW))
        .unwrap();
    assert!(mem.register_store_accepted(WORD, DATA, 0x100));
    assert!(!mem.register_store_accepted(WORD, DATA + 1, 0x100));
    let mut staging = StagingMemory::new();
    staging.stage(StagedWrite::new(range(WORD, 4), &DATA.to_be_bytes()));
    assert_eq!(staging.drain_into(&mut mem), Ok(1));
    assert_eq!(mem.register_word(WORD), Some(RegisterWord::known(DATA)));
}

#[test]
fn the_validation_reads_the_bytes_of_earlier_writes_that_cover_part_of_the_word() {
    let word = WINDOW.real + 0x100;
    // The word holds 12 34 56 78. The first write covers its last two bytes
    // and the second write covers its first two, so it reads 33 44 AA BB.
    let batch = |stored: u32| {
        let mut staging = StagingMemory::new();
        staging.stage(StagedWrite::new(
            range(word + 2, 4),
            &[0xAA, 0xBB, 0xCC, 0xDD],
        ));
        staging.stage(StagedWrite::new(
            range(word - 2, 4),
            &[0x11, 0x22, 0x33, 0x44],
        ));
        staging.stage(StagedWrite::new(range(WORD, 4), &stored.to_be_bytes()));
        staging
    };
    let mut mem = register_memory();
    mem.apply_dma_window_change(DmaWindowChange::Map(WINDOW))
        .unwrap();
    let mut stale = batch(0x3344_AABC);
    assert_eq!(
        stale.drain_into(&mut mem),
        Err(MemError::RegisterStoreRefused { real: WORD })
    );
    stale.clear();
    assert_eq!(batch(0x3344_AABB).drain_into(&mut mem), Ok(3));
    assert_eq!(
        mem.register_word(WORD),
        Some(RegisterWord::known(0x3344_AABB))
    );
}

/// A batch that writes `written` to the device word and then stores
/// `stored` to the register word.
fn device_word_then_store(written: u32, stored: u32) -> StagingMemory {
    let mut staging = StagingMemory::new();
    staging.stage(StagedWrite::new(
        range(WINDOW.real + 0x100, 4),
        &written.to_be_bytes(),
    ));
    staging.stage(StagedWrite::new(range(WORD, 4), &stored.to_be_bytes()));
    staging
}

#[test]
fn the_validation_of_a_register_store_reads_the_earlier_writes_of_its_batch() {
    let mut mem = register_memory();
    mem.apply_dma_window_change(DmaWindowChange::Map(WINDOW))
        .unwrap();
    let mut stale = device_word_then_store(DATA + 1, DATA);
    assert_eq!(
        stale.drain_into(&mut mem),
        Err(MemError::RegisterStoreRefused { real: WORD })
    );
    stale.clear();
    assert_eq!(mem.dma_view().read_be_u32(1, 1, DATA_BUS), Some(DATA));
    assert_eq!(mem.register_word(WORD), Some(RegisterWord::UNKNOWN));
    let mut fresh = device_word_then_store(DATA + 1, DATA + 1);
    assert_eq!(fresh.drain_into(&mut mem), Ok(2));
    assert_eq!(mem.register_word(WORD), Some(RegisterWord::known(DATA + 1)));
}
