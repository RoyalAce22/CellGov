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
fn a_write_after_the_register_store_into_a_window_written_before_it_is_refused() {
    let mut mem = memory(settle);
    let mut staging = batch(&[(INSIDE, 7), (WORD, 1), (INSIDE + 4, 7)]);
    assert_eq!(staging.drain_into(&mut mem), unsettled(INSIDE + 4));
    staging.clear();
    let mut beside = batch(&[(INSIDE, 7), (WORD, 1), (BESIDE, 7)]);
    assert_eq!(beside.drain_into(&mut mem), Ok(3));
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
