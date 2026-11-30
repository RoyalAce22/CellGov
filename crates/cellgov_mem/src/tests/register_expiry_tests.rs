//! The expiry of a register file runs in the commit that ends a DMA
//! window's generation, so a load reads only facts that still hold.

use super::*;
use crate::{GuestAddr, PageSize, Region, StagedWrite, StagingMemory};

const SPAN: (u64, u64) = (0x240_0381_0000, 0x1_0000);
const WORD: u64 = SPAN.0 + 0x10;
const READER: u64 = 0x8000_0000_0000_1000;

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

/// The word that a store of 1 makes known.
const FACT: u32 = 0x5A;

fn range(addr: u64, len: u64) -> ByteRange {
    ByteRange::new(GuestAddr::new(addr), len).unwrap()
}

/// A rule whose store of 1 makes the register word a known [`FACT`] and
/// records the generation of [`WINDOW`] in the record word.
fn record_fact(
    words: &mut [RegisterWord],
    _index: usize,
    store: RegisterStore,
    dma: DmaView<'_>,
) -> bool {
    let Some((_, generation)) = dma.window_generation(1, 1, WINDOW.bus_address) else {
        return false;
    };
    if store.value != 1 {
        return false;
    }
    words[0] = RegisterWord::known(FACT);
    words[1] = RegisterWord::known(generation as u32);
    true
}

/// An expiry that forgets the register word and empties the record when
/// the record names a generation of `ended`.
fn forget_fact(words: &mut [RegisterWord], change: &crate::RegisterChange<'_>) -> bool {
    let ended = change.ended;
    if ended.contains(&u64::from(words[1].value)) {
        words[0] = RegisterWord::UNKNOWN;
        words[1] = RegisterWord::known(0);
    }
    true
}

/// A memory whose register file holds a known [`FACT`] that rests on
/// [`WINDOW`], with a reader that keeps every bit.
fn recorded(expiry: Option<RegisterExpiry>) -> GuestMemory {
    let mut mem =
        GuestMemory::from_regions(vec![Region::new(0, 0x4000, "main", PageSize::Page4K)]).unwrap();
    mem.apply_dma_window_change(DmaWindowChange::Map(WINDOW))
        .unwrap();
    mem.declare_unmodelled(SPAN.0, SPAN.1).unwrap();
    mem.declare_registers_with_record(&[(WORD, RegisterWord::UNKNOWN)], 1, record_fact, expiry)
        .unwrap();
    mem.declare_register_reader(WORD, READER, u32::MAX, None)
        .unwrap();
    let mut staging = StagingMemory::new();
    staging.stage(StagedWrite::new(range(WORD, 4), &1u32.to_be_bytes()));
    assert_eq!(staging.drain_into(&mut mem), Ok(1));
    assert_eq!(mem.register_word(WORD), Some(RegisterWord::known(FACT)));
    mem
}

#[test]
fn a_committed_write_into_a_recorded_window_ends_the_fact_before_the_next_load() {
    let mut mem = recorded(Some(forget_fact));
    assert!(mem.register_read(WORD, READER).is_some());
    mem.apply_commit(range(INSIDE, 4), &[0; 4]).unwrap();
    assert_eq!(mem.register_word(WORD), Some(RegisterWord::UNKNOWN));
    assert_eq!(mem.register_read(WORD, READER), None);
}

#[test]
fn a_committed_write_beside_every_window_keeps_the_fact() {
    let mut mem = recorded(Some(forget_fact));
    mem.apply_commit(range(BESIDE, 4), &[0; 4]).unwrap();
    assert_eq!(mem.register_word(WORD), Some(RegisterWord::known(FACT)));
    assert!(mem.register_read(WORD, READER).is_some());
}

#[test]
fn each_change_to_the_windows_of_the_device_ends_the_fact() {
    type Change = fn(&mut GuestMemory);
    let cases: [(&str, Change); 3] = [
        ("close", |m| {
            m.apply_dma_window_change(DmaWindowChange::Close { bus: 1, device: 1 })
                .unwrap()
        }),
        ("unmap", |m| {
            m.apply_dma_window_change(DmaWindowChange::Unmap {
                bus: 1,
                device: 1,
                bus_address: WINDOW.bus_address,
            })
            .unwrap()
        }),
        ("map of another window", |m| {
            m.apply_dma_window_change(DmaWindowChange::Map(DmaWindow {
                bus_address: 0xD000_0000,
                ..WINDOW
            }))
            .unwrap()
        }),
    ];
    assert_eq!(cases.len(), 3);
    for (what, change) in cases {
        let mut mem = recorded(Some(forget_fact));
        change(&mut mem);
        assert_eq!(mem.register_read(WORD, READER), None, "{what}");
    }
}

#[test]
fn a_change_to_the_windows_of_another_device_keeps_the_fact() {
    let mut mem = recorded(Some(forget_fact));
    mem.apply_dma_window_change(DmaWindowChange::Map(DmaWindow {
        device: 2,
        ..WINDOW
    }))
    .unwrap();
    assert_eq!(mem.register_word(WORD), Some(RegisterWord::known(FACT)));
}

#[test]
fn a_file_with_no_expiry_keeps_its_words_over_a_write_into_the_window() {
    let mut mem = recorded(None);
    mem.apply_commit(range(INSIDE, 4), &[0; 4]).unwrap();
    assert_eq!(mem.register_word(WORD), Some(RegisterWord::known(FACT)));
}

#[test]
fn the_content_hash_holds_the_expired_words() {
    let mut expired = recorded(Some(forget_fact));
    let mut kept = recorded(None);
    assert_eq!(expired.content_hash(), kept.content_hash());
    expired.apply_commit(range(INSIDE, 4), &[0; 4]).unwrap();
    kept.apply_commit(range(INSIDE, 4), &[0; 4]).unwrap();
    // Same bytes and generations; only the expired register words differ.
    assert_ne!(expired.content_hash(), kept.content_hash());
    assert_eq!(expired.content_hash(), expired.content_hash_from_scratch());
}
