//! A change that a register file cannot settle is refused before it
//! lands: by the validation of a staged write, and by
//! [`GuestMemory::unsettled_by`] for a hypervisor answer.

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

/// A rule with these stores:
/// - 1 makes the register word a known 1 and records the generation of
///   [`WINDOW`];
/// - 2 lands only while the register word is unknown.
fn record_or_check(
    words: &mut [RegisterWord],
    _index: usize,
    store: RegisterStore,
    dma: DmaView<'_>,
) -> bool {
    match store.value {
        1 => {
            let Some((_, generation)) = dma.window_generation(1, 1, WINDOW.bus_address) else {
                return false;
            };
            words[0] = RegisterWord::known(1);
            words[1] = RegisterWord::known(generation as u32);
            true
        }
        2 => words[0].known == 0,
        _ => false,
    }
}

/// Forgets the register word and empties the record when the record
/// names a generation of `ended`.
fn forget(words: &mut [RegisterWord], change: &crate::RegisterChange<'_>) -> bool {
    let ended = change.ended;
    let named = words[1].value != 0 && ended.contains(&u64::from(words[1].value));
    if named {
        words[0] = RegisterWord::UNKNOWN;
        words[1] = RegisterWord::known(0);
    }
    named
}

/// As [`forget`], and settles every change.
fn settle(words: &mut [RegisterWord], change: &crate::RegisterChange<'_>) -> bool {
    forget(words, change);
    true
}

/// As [`forget`], and settles no change that its record names.
fn refuse(words: &mut [RegisterWord], change: &crate::RegisterChange<'_>) -> bool {
    !forget(words, change)
}

/// As [`refuse`], and forgets the record first when the change writes
/// the register word.
fn refuse_after_a_write_of_the_word(
    words: &mut [RegisterWord],
    change: &crate::RegisterChange<'_>,
) -> bool {
    if change.written.iter().any(|w| w.start().raw() == WORD) {
        words[0] = RegisterWord::UNKNOWN;
        words[1] = RegisterWord::known(0);
    }
    refuse(words, change)
}

/// A memory with [`WINDOW`] and one register file with `expiry`.
fn memory(expiry: RegisterExpiry) -> GuestMemory {
    let mut mem =
        GuestMemory::from_regions(vec![Region::new(0, 0x4000, "main", PageSize::Page4K)]).unwrap();
    mem.apply_dma_window_change(DmaWindowChange::Map(WINDOW))
        .unwrap();
    mem.declare_unmodelled(SPAN.0, SPAN.1).unwrap();
    mem.declare_registers_with_record(
        &[(WORD, RegisterWord::UNKNOWN)],
        1,
        record_or_check,
        Some(expiry),
    )
    .unwrap();
    mem
}

/// As [`memory`], after a store of 1 records [`WINDOW`].
fn recorded(expiry: RegisterExpiry) -> GuestMemory {
    let mut mem = memory(expiry);
    assert_eq!(batch(&[(WORD, 1)]).drain_into(&mut mem), Ok(1));
    mem
}

/// A batch of 4-byte writes of each value at each address, in order.
fn batch(writes: &[(u64, u32)]) -> StagingMemory {
    let mut staging = StagingMemory::new();
    for &(addr, value) in writes {
        staging.stage(StagedWrite::new(range(addr, 4), &value.to_be_bytes()));
    }
    staging
}

fn unsettled(addr: u64) -> Result<usize, MemError> {
    Err(MemError::RegisterChangeUnsettled { real: WORD, addr })
}

/// The generation of [`WINDOW`] and the word at [`INSIDE`].
fn window_state(mem: &GuestMemory) -> (u64, Vec<u8>) {
    let view = mem.dma_view();
    let generation = view.window_generation(1, 1, WINDOW.bus_address).unwrap().1;
    (generation, mem.read(range(INSIDE, 4)).unwrap().to_vec())
}

#[test]
fn a_write_into_a_recorded_window_that_the_file_cannot_settle_is_refused_and_lands_nothing() {
    let mut mem = recorded(refuse);
    let before = (window_state(&mem), mem.register_word(WORD));
    let mut staging = batch(&[(INSIDE, 7)]);
    assert_eq!(staging.drain_into(&mut mem), unsettled(INSIDE));
    staging.clear();
    assert_eq!((window_state(&mem), mem.register_word(WORD)), before);
}

#[test]
fn a_write_beside_every_window_lands_over_a_file_that_settles_nothing() {
    let mut mem = recorded(refuse);
    assert_eq!(batch(&[(BESIDE, 7)]).drain_into(&mut mem), Ok(1));
    assert_eq!(mem.register_word(WORD), Some(RegisterWord::known(1)));
}

#[test]
fn a_write_after_the_batchs_register_store_is_checked_against_the_words_the_store_leaves() {
    // The committed record is empty, so only the stored record names the window.
    let mut mem = memory(refuse);
    let mut staging = batch(&[(WORD, 1), (INSIDE, 7)]);
    assert_eq!(staging.drain_into(&mut mem), unsettled(INSIDE));
    staging.clear();
    assert_eq!(mem.register_word(WORD), Some(RegisterWord::UNKNOWN));
}

#[test]
fn the_register_store_is_no_write_that_the_expiry_of_a_later_write_sees_as_earlier() {
    // The write between the store and the checked write ends the
    // generation of a second window, so the expiry runs for it.
    let second = DmaWindow {
        bus_address: 0xC100_0000,
        real: 0x3000,
        ..WINDOW
    };
    let mut mem = memory(refuse_after_a_write_of_the_word);
    mem.apply_dma_window_change(DmaWindowChange::Map(second))
        .unwrap();
    let mut staging = batch(&[(WORD, 1), (second.real + 0x100, 5), (INSIDE, 7)]);
    assert_eq!(staging.drain_into(&mut mem), unsettled(INSIDE));
    staging.clear();
    assert_eq!(mem.register_word(WORD), Some(RegisterWord::UNKNOWN));
}

#[test]
fn a_store_after_an_earlier_write_records_the_generation_that_the_drain_gives_the_window() {
    let mut settling = memory(settle);
    let stored = batch(&[(INSIDE, 7), (WORD, 1), (INSIDE + 4, 7)]).drain_into(&mut settling);
    assert_eq!(stored, Ok(3));
    assert_eq!(settling.register_word(WORD), Some(RegisterWord::UNKNOWN));
    let mut refusing = memory(refuse);
    let mut staging = batch(&[(INSIDE, 7), (WORD, 1), (INSIDE + 4, 7)]);
    assert_eq!(staging.drain_into(&mut refusing), unsettled(INSIDE + 4));
    staging.clear();
    assert_eq!(refusing.register_word(WORD), Some(RegisterWord::UNKNOWN));
    assert_eq!(
        batch(&[(INSIDE, 7), (WORD, 1)]).drain_into(&mut refusing),
        Ok(2)
    );
    assert_eq!(refusing.register_word(WORD), Some(RegisterWord::known(1)));
    let mut later = batch(&[(INSIDE, 7)]);
    assert_eq!(later.drain_into(&mut refusing), unsettled(INSIDE));
    later.clear();
}

#[test]
fn a_register_store_is_validated_against_the_words_after_the_batchs_earlier_expiry() {
    let mut mem = recorded(settle);
    assert_eq!(batch(&[(INSIDE, 7), (WORD, 2)]).drain_into(&mut mem), Ok(2));
    assert_eq!(mem.register_word(WORD), Some(RegisterWord::UNKNOWN));
}

#[test]
fn unsettled_by_names_the_file_for_a_hypervisor_change_of_a_recorded_window() {
    let mem = recorded(refuse);
    let unmap = DmaWindowChange::Unmap {
        bus: 1,
        device: 1,
        bus_address: WINDOW.bus_address,
    };
    let other_device = DmaWindowChange::Close { bus: 1, device: 2 };
    assert_eq!(mem.unsettled_by(&[], &[unmap]), Some(WORD));
    assert_eq!(mem.unsettled_by(&[range(INSIDE, 8)], &[]), Some(WORD));
    assert_eq!(mem.unsettled_by(&[range(BESIDE, 8)], &[other_device]), None);
    assert_eq!(recorded(settle).unsettled_by(&[], &[unmap]), None);
}

/// Refuses each change that names the device of [`WINDOW`] as remapped.
fn refuse_remapped(_: &mut [RegisterWord], change: &crate::RegisterChange<'_>) -> bool {
    !change.remapped.contains(&(1, 1))
}

/// Forgets the register word and empties the record when the change names
/// the device of [`WINDOW`] as remapped, and settles every change.
fn forget_remapped(words: &mut [RegisterWord], change: &crate::RegisterChange<'_>) -> bool {
    if change.remapped.contains(&(1, 1)) {
        words[0] = RegisterWord::UNKNOWN;
        words[1] = RegisterWord::known(0);
    }
    true
}

#[test]
fn the_expiry_of_a_hypervisor_change_gets_the_device_it_names_and_a_write_names_none() {
    let mut mem = memory(refuse_remapped);
    let unmap = DmaWindowChange::Unmap {
        bus: 1,
        device: 1,
        bus_address: WINDOW.bus_address,
    };
    assert_eq!(mem.unsettled_by(&[], &[unmap]), Some(WORD));
    assert_eq!(mem.unsettled_by(&[range(INSIDE, 8)], &[]), None);
    let before = mem.content_hash();
    assert_eq!(
        mem.apply_dma_window_change(unmap),
        Err(MemError::RegisterWindowChangeUnsettled {
            real: WORD,
            bus: 1,
            device: 1,
        })
    );
    assert_eq!(mem.content_hash(), before);
    assert_eq!(mem.dma_windows().count(), 1);
}

#[test]
fn the_expiry_that_a_window_change_runs_gets_the_device_and_a_write_gets_none() {
    let mut mem = recorded(forget_remapped);
    mem.apply_commit(range(INSIDE, 4), &[0; 4]).unwrap();
    assert_eq!(mem.register_word(WORD), Some(RegisterWord::known(1)));
    mem.apply_dma_window_change(DmaWindowChange::Close { bus: 1, device: 1 })
        .unwrap();
    assert_eq!(mem.register_word(WORD), Some(RegisterWord::UNKNOWN));
}
