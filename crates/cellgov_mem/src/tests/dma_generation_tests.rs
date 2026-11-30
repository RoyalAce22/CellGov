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

/// A real address inside [`WINDOW`], and one beside it.
const INSIDE: u64 = WINDOW.real + 0x100;
const BESIDE: u64 = WINDOW.real + WINDOW.length;

fn range(addr: u64, len: u64) -> ByteRange {
    ByteRange::new(GuestAddr::new(addr), len).unwrap()
}

fn memory() -> GuestMemory {
    let mut mem =
        GuestMemory::from_regions(vec![Region::new(0, 0x4000, "main", PageSize::Page4K)]).unwrap();
    mem.apply_dma_window_change(DmaWindowChange::Map(WINDOW))
        .unwrap();
    mem
}

/// The generation of each window of `device` of bus 1, read at the
/// window's first word.
fn generations(mem: &GuestMemory, device: u64) -> Vec<u64> {
    let view = mem.dma_view();
    mem.dma_windows()
        .filter(|w| w.bus == 1 && w.device == device)
        .map(|w| view.window_generation(1, device, w.bus_address).unwrap().1)
        .collect()
}

#[test]
fn a_write_over_a_window_gives_it_a_new_generation_and_a_write_beside_it_does_not() {
    let mut mem = memory();
    let first = generations(&mem, 1);
    assert_eq!(first.len(), 1);
    mem.apply_commit(range(BESIDE, 4), &[1; 4]).unwrap();
    assert_eq!(generations(&mem, 1), first);
    mem.apply_commit(range(WINDOW.real - 4, 4), &[1; 4])
        .unwrap();
    assert_eq!(generations(&mem, 1), first);
    mem.apply_commit(range(INSIDE, 4), &[0; 4]).unwrap();
    let second = generations(&mem, 1);
    assert_ne!(second, first);
    assert!(!mem.dma_view().generation_holds(1, 1, first[0]));
    assert!(mem.dma_view().generation_holds(1, 1, second[0]));
    assert!(!mem.dma_view().generation_holds(1, 2, second[0]));
}

#[test]
fn a_write_of_no_byte_inside_a_window_keeps_its_generation_and_its_record() {
    let mut mem = recording_memory();
    let held = generations(&mem, 1);
    mem.apply_commit(range(INSIDE, 0), &[]).unwrap();
    assert_eq!(generations(&mem, 1), held);
    // The validation of a store after the empty write sees the window kept.
    let mut staging = StagingMemory::new();
    staging.stage(StagedWrite::new(range(INSIDE, 0), &[]));
    staging.stage(StagedWrite::new(range(WORD, 4), &2u32.to_be_bytes()));
    assert_eq!(staging.drain_into(&mut mem), Ok(2));
    assert_eq!(generations(&mem, 1), held);
}

#[test]
fn a_write_across_the_real_address_of_a_window_of_no_byte_keeps_its_generation() {
    let empty = DmaWindow {
        device: 2,
        real: INSIDE + 2,
        length: 0,
        ..WINDOW
    };
    let mut mem = memory();
    mem.apply_dma_window_change(DmaWindowChange::Map(empty))
        .unwrap();
    let held = |m: &GuestMemory| -> Vec<u64> {
        (1..=8)
            .filter(|&g| m.dma_view().generation_holds(1, 2, g))
            .collect()
    };
    let before = held(&mem);
    assert_eq!(before.len(), 1);
    mem.apply_commit(range(INSIDE, 4), &[0; 4]).unwrap();
    assert_eq!(held(&mem), before);
}

#[test]
fn a_change_to_a_window_of_a_device_renews_each_window_of_that_device_only() {
    let other = DmaWindow {
        bus_address: 0xC001_0000,
        real: 0x2000,
        ..WINDOW
    };
    let elsewhere = DmaWindow {
        device: 2,
        ..WINDOW
    };
    let mut mem = memory();
    mem.apply_dma_window_change(DmaWindowChange::Map(other))
        .unwrap();
    mem.apply_dma_window_change(DmaWindowChange::Map(elsewhere))
        .unwrap();
    let (before, apart) = (generations(&mem, 1), generations(&mem, 2));
    assert_eq!(before.len(), 2);
    mem.apply_dma_window_change(DmaWindowChange::Map(other))
        .unwrap();
    let after = generations(&mem, 1);
    assert_eq!(after.len(), 2);
    assert!(after.iter().all(|g| !before.contains(g)), "{after:?}");
    assert_eq!(generations(&mem, 2), apart);
    mem.apply_dma_window_change(DmaWindowChange::Unmap {
        bus: 1,
        device: 1,
        bus_address: other.bus_address,
    })
    .unwrap();
    let kept = generations(&mem, 1);
    assert_eq!(kept.len(), 1);
    assert!(!after.contains(&kept[0]));
    mem.apply_dma_window_change(DmaWindowChange::Close { bus: 1, device: 1 })
        .unwrap();
    assert!(!mem.dma_view().generation_holds(1, 1, kept[0]));
    assert_eq!(mem.dma_windows().filter(|w| w.device == 1).count(), 0);
    assert_eq!(generations(&mem, 2), apart);
}

#[test]
fn a_view_after_an_earlier_write_reads_the_generations_that_the_write_gives() {
    let mem = memory();
    let committed = generations(&mem, 1)[0];
    let beside = [StagedWrite::new(range(BESIDE, 4), &[0; 4])];
    let mut kept = mem.dma_windows.clone();
    let mut clock = mem.dma_clock;
    assert!(GuestMemory::renew_generations(&mut kept, &mut clock, beside[0].range).is_empty());
    let view = mem.dma_view_after(&beside, &kept);
    assert_eq!(
        view.window_generation(1, 1, WINDOW.bus_address)
            .map(|(_, g)| g),
        Some(committed)
    );
    assert!(view.generation_holds(1, 1, committed));
    assert!(view.written_earlier(range(BESIDE + 3, 4)));
    assert!(!view.written_earlier(range(BESIDE + 4, 4)));
    let inside = [StagedWrite::new(range(INSIDE, 4), &[0; 4])];
    let mut renewed = mem.dma_windows.clone();
    let ended = GuestMemory::renew_generations(&mut renewed, &mut clock, inside[0].range);
    assert_eq!(ended, [committed]);
    let view = mem.dma_view_after(&inside, &renewed);
    assert_eq!(
        view.window_generation(1, 1, WINDOW.bus_address)
            .map(|(_, g)| g),
        Some(clock)
    );
    assert_ne!(clock, committed);
    assert!(!view.generation_holds(1, 1, committed));
    assert!(view.generation_holds(1, 1, clock));
    assert!(view.written_earlier(range(INSIDE + 3, 4)));
    assert!(!view.written_earlier(range(INSIDE + 4, 4)));
}

/// A rule whose store of 1 records the generation of the device's window
/// in its record word, and whose store of 2 lands only while the
/// recorded generation holds.
fn keep_generation(
    words: &mut [RegisterWord],
    _index: usize,
    store: RegisterStore,
    dma: DmaView<'_>,
) -> bool {
    match store.value {
        1 => {
            let generation = dma
                .window_generation(1, 1, WINDOW.bus_address)
                .map_or(0, |(_, g)| g);
            words[1] = RegisterWord::known(generation as u32);
            true
        }
        2 => dma.generation_holds(1, 1, u64::from(words[1].value)),
        _ => false,
    }
}

fn recording_memory() -> GuestMemory {
    let mut mem = memory();
    mem.declare_unmodelled(SPAN.0, SPAN.1).unwrap();
    mem.declare_registers_with_record(&[(WORD, RegisterWord::UNKNOWN)], 1, keep_generation, None)
        .unwrap();
    let mut staging = StagingMemory::new();
    staging.stage(StagedWrite::new(range(WORD, 4), &1u32.to_be_bytes()));
    assert_eq!(staging.drain_into(&mut mem), Ok(1));
    mem
}

/// A batch that writes 4 bytes at `real`, then stores 2 to the register.
fn write_then_check(real: u64) -> StagingMemory {
    let mut staging = StagingMemory::new();
    staging.stage(StagedWrite::new(range(real, 4), &[0; 4]));
    staging.stage(StagedWrite::new(range(WORD, 4), &2u32.to_be_bytes()));
    staging
}

#[test]
fn a_store_validated_after_a_write_over_a_recorded_window_of_its_batch_sees_the_generation_gone() {
    let mut mem = recording_memory();
    assert_eq!(write_then_check(BESIDE).drain_into(&mut mem), Ok(2));
    let held = generations(&mem, 1);
    let mut refused = write_then_check(INSIDE);
    assert_eq!(
        refused.drain_into(&mut mem),
        Err(MemError::RegisterStoreRefused { real: WORD })
    );
    refused.clear();
    // The validation refused the batch, so its write did not land.
    assert_eq!(generations(&mem, 1), held);
}

#[test]
fn the_content_hash_covers_the_window_generations_and_the_record_words() {
    let mut mem = memory();
    let before = mem.content_hash();
    // The same bytes again: only the generation changes.
    mem.apply_commit(range(INSIDE, 4), &[0; 4]).unwrap();
    assert_ne!(mem.content_hash(), before);
    assert_eq!(mem.content_hash(), mem.content_hash_from_scratch());

    let mut recorded = recording_memory();
    let mut unrecorded = memory();
    unrecorded.declare_unmodelled(SPAN.0, SPAN.1).unwrap();
    unrecorded
        .declare_registers_with_record(&[(WORD, RegisterWord::UNKNOWN)], 1, keep_generation, None)
        .unwrap();
    // Both files hold an unknown register word; only the record words differ.
    assert_eq!(recorded.register_word(WORD), Some(RegisterWord::UNKNOWN));
    assert_ne!(recorded.content_hash(), unrecorded.content_hash());
    recorded.reset_registers();
    assert_eq!(
        recorded.content_hash_from_scratch(),
        unrecorded.content_hash_from_scratch()
    );
}
