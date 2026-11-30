//! The memory keeps a named owned range: it refuses each change of a
//! register file's words that releases or moves the range, or that gives
//! owned bytes the owner cannot name.

use super::*;
use crate::{GuestAddr, PageSize, Region, StagedWrite, StagingMemory};

const SPAN: (u64, u64) = (0x240_0381_0000, 0x1_0000);
const FILE: u64 = SPAN.0 + 0x10;
const OWNED_AT: u64 = 0x1080;
const OWNED_LEN: u64 = 8;

/// A stored value that makes the record word unknown.
const RELEASE: u32 = u32::MAX;

/// A stored value that makes the record word partly known.
const PARTLY: u32 = u32::MAX - 1;

fn range(addr: u64, len: u64) -> ByteRange {
    ByteRange::new(GuestAddr::new(addr), len).unwrap()
}

/// A rule that sets the record word from the stored value: unknown for
/// [`RELEASE`], partly known for [`PARTLY`], else the known value.
fn steer(words: &mut [RegisterWord], _: usize, store: RegisterStore, _: DmaView<'_>) -> bool {
    words[1] = match store.value {
        RELEASE => RegisterWord::UNKNOWN,
        PARTLY => RegisterWord {
            value: 0,
            known: 0xFFFF,
        },
        value => RegisterWord::known(value),
    };
    true
}

/// The 8 bytes at the record word's value while that word is known, no
/// byte while it has no known bit, and unnamed bytes otherwise.
fn at_record(words: &[RegisterWord]) -> OwnedBytes {
    let w = words[1];
    match w.known {
        u32::MAX => OwnedBytes::Range(range(u64::from(w.value), OWNED_LEN)),
        0 => OwnedBytes::Nothing,
        _ => OwnedBytes::Unnamed,
    }
}

fn memory() -> GuestMemory {
    let mut mem =
        GuestMemory::from_regions(vec![Region::new(0, 0x4000, "main", PageSize::Page4K)]).unwrap();
    mem.declare_unmodelled(SPAN.0, SPAN.1).unwrap();
    mem.declare_registers_with_record(&[(FILE, RegisterWord::UNKNOWN)], 1, steer, None)
        .unwrap();
    mem.declare_register_owner(FILE, at_record).unwrap();
    mem
}

fn store(mem: &mut GuestMemory, value: u32) -> Result<usize, MemError> {
    let mut staging = StagingMemory::new();
    staging.stage(StagedWrite::new(range(FILE, 4), &value.to_be_bytes()));
    let drained = staging.drain_into(mem);
    staging.clear();
    drained
}

/// A memory whose device owns `[OWNED_AT, OWNED_AT + OWNED_LEN)`.
fn owning() -> GuestMemory {
    let mut mem = memory();
    store(&mut mem, OWNED_AT as u32).unwrap();
    assert_eq!(mem.owned_in(0, 0x4000), Some((OWNED_AT, FILE)));
    mem
}

#[test]
fn a_store_that_moves_a_named_range_is_refused_and_the_range_stays_owned() {
    let mut mem = owning();
    assert!(matches!(
        store(&mut mem, OWNED_AT as u32 + 0x100),
        Err(MemError::RegisterStoreRefused { .. })
    ));
    assert_eq!(mem.owned_in(0, 0x4000), Some((OWNED_AT, FILE)));
}

#[test]
fn a_store_that_releases_a_named_range_is_refused_and_the_range_stays_owned() {
    let mut mem = owning();
    assert!(matches!(
        store(&mut mem, RELEASE),
        Err(MemError::RegisterStoreRefused { .. })
    ));
    assert_eq!(mem.owned_in(0, 0x4000), Some((OWNED_AT, FILE)));
}

#[test]
fn a_store_that_names_the_same_range_again_is_accepted() {
    let mut mem = owning();
    assert_eq!(store(&mut mem, OWNED_AT as u32), Ok(1));
    assert_eq!(mem.owned_in(0, 0x4000), Some((OWNED_AT, FILE)));
}

/// The empty range at the record word's value while that word is known,
/// no byte while it has no known bit.
fn empty_at_record(words: &[RegisterWord]) -> OwnedBytes {
    match at_record(words) {
        OwnedBytes::Range(r) => OwnedBytes::Range(range(r.start().raw(), 0)),
        other => other,
    }
}

#[test]
fn a_store_that_moves_an_empty_named_range_is_accepted() {
    let mut mem = memory();
    mem.declare_register_owner(FILE, empty_at_record).unwrap();
    assert_eq!(store(&mut mem, OWNED_AT as u32), Ok(1));
    assert_eq!(store(&mut mem, OWNED_AT as u32 + 0x100), Ok(1));
    assert_eq!(mem.owned_in(0, 0x4000), None);
}

/// The 8 bytes at the value of the declared word while that word is
/// known, no byte while it has no known bit, and unnamed bytes otherwise.
fn at_declared(words: &[RegisterWord]) -> OwnedBytes {
    let w = words[0];
    match w.known {
        u32::MAX => OwnedBytes::Range(range(u64::from(w.value), OWNED_LEN)),
        0 => OwnedBytes::Nothing,
        _ => OwnedBytes::Unnamed,
    }
}

/// A rule that makes the declared word the stored value.
fn take_declared(
    words: &mut [RegisterWord],
    _: usize,
    store: RegisterStore,
    _: DmaView<'_>,
) -> bool {
    words[0] = RegisterWord::known(store.value);
    true
}

#[test]
fn an_owner_whose_words_at_the_declaration_give_unnamed_bytes_is_refused() {
    let mut mem =
        GuestMemory::from_regions(vec![Region::new(0, 0x4000, "main", PageSize::Page4K)]).unwrap();
    mem.declare_unmodelled(SPAN.0, SPAN.1).unwrap();
    let partly = RegisterWord {
        value: 0,
        known: 0xFFFF,
    };
    mem.declare_registers(&[(FILE, partly)], take_declared)
        .unwrap();
    store(&mut mem, OWNED_AT as u32).unwrap();
    assert_eq!(
        mem.declare_register_owner(FILE, at_declared),
        Err(MemError::RegisterOwnerUnnamed { real: FILE })
    );
}

#[test]
fn a_store_that_gives_unnamed_owned_bytes_is_refused() {
    let mut mem = memory();
    let before = mem.content_hash();
    assert!(matches!(
        store(&mut mem, PARTLY),
        Err(MemError::RegisterStoreRefused { .. })
    ));
    assert_eq!(mem.register_word(FILE), Some(RegisterWord::UNKNOWN));
    assert_eq!(mem.owned_in(0, 0x4000), None);
    assert_eq!(mem.content_hash(), before);
}

/// A rule that makes the declared word partly known.
fn make_partly(words: &mut [RegisterWord], _: usize, _: RegisterStore, _: DmaView<'_>) -> bool {
    words[0] = RegisterWord {
        value: 0,
        known: 0xFFFF,
    };
    true
}

#[test]
fn an_owner_whose_installed_words_give_unnamed_bytes_is_refused() {
    let mut mem =
        GuestMemory::from_regions(vec![Region::new(0, 0x4000, "main", PageSize::Page4K)]).unwrap();
    mem.declare_unmodelled(SPAN.0, SPAN.1).unwrap();
    mem.declare_registers(&[(FILE, RegisterWord::UNKNOWN)], make_partly)
        .unwrap();
    store(&mut mem, 0).unwrap();
    assert_eq!(
        mem.declare_register_owner(FILE, at_declared),
        Err(MemError::RegisterOwnerUnnamed { real: FILE })
    );
}

/// An owner that gives unnamed bytes for every word.
fn always_unnamed(_: &[RegisterWord]) -> OwnedBytes {
    OwnedBytes::Unnamed
}

#[test]
fn an_owner_whose_declared_words_give_unnamed_bytes_is_refused() {
    let mut mem = memory();
    assert_eq!(
        mem.declare_register_owner(FILE, always_unnamed),
        Err(MemError::RegisterOwnerUnnamed { real: FILE })
    );
}

const WINDOW: DmaWindow = DmaWindow {
    bus: 1,
    device: 1,
    bus_address: 0xC000_0000,
    real: 0x2000,
    length: 0x1000,
};

/// A rule whose store records the generation of [`WINDOW`] in the record
/// word, so the device owns 8 bytes at the generation's value.
fn record_generation(
    words: &mut [RegisterWord],
    _: usize,
    _: RegisterStore,
    dma: DmaView<'_>,
) -> bool {
    let Some((_, generation)) = dma.window_generation(1, 1, WINDOW.bus_address) else {
        return false;
    };
    words[1] = RegisterWord::known(generation as u32);
    true
}

/// An expiry that makes the record word unknown for every ended
/// generation, which releases the range.
fn release_on_end(words: &mut [RegisterWord], _: &crate::RegisterChange<'_>) -> bool {
    words[1] = RegisterWord::UNKNOWN;
    true
}

/// An expiry that notes in the declared word that a generation ended and
/// keeps the record word, so the owned range stays.
fn note_end(words: &mut [RegisterWord], _: &crate::RegisterChange<'_>) -> bool {
    words[0] = RegisterWord::known(7);
    true
}

#[test]
fn an_expiry_that_keeps_the_named_range_settles_the_change_and_its_words_land() {
    let mut mem =
        GuestMemory::from_regions(vec![Region::new(0, 0x4000, "main", PageSize::Page4K)]).unwrap();
    mem.apply_dma_window_change(DmaWindowChange::Map(WINDOW))
        .unwrap();
    mem.declare_unmodelled(SPAN.0, SPAN.1).unwrap();
    mem.declare_registers_with_record(
        &[(FILE, RegisterWord::UNKNOWN)],
        1,
        record_generation,
        Some(note_end),
    )
    .unwrap();
    mem.declare_register_owner(FILE, at_record).unwrap();
    store(&mut mem, 0).unwrap();
    assert_eq!(mem.register_word(FILE), Some(RegisterWord::UNKNOWN));
    let owned = mem.owned_in(0, 0x4000);
    assert!(owned.is_some());
    assert_eq!(mem.apply_commit(range(0x100, 4), &[1; 4]), Ok(()));
    assert_eq!(mem.register_word(FILE), Some(RegisterWord::UNKNOWN));
    assert_eq!(
        mem.apply_commit(range(WINDOW.real + 0x100, 4), &[0; 4]),
        Ok(())
    );
    assert_eq!(mem.register_word(FILE), Some(RegisterWord::known(7)));
    assert_eq!(mem.owned_in(0, 0x4000), owned);
}

#[test]
fn an_expiry_that_releases_a_named_range_is_unsettled_and_the_range_stays_owned() {
    let mut mem =
        GuestMemory::from_regions(vec![Region::new(0, 0x4000, "main", PageSize::Page4K)]).unwrap();
    mem.apply_dma_window_change(DmaWindowChange::Map(WINDOW))
        .unwrap();
    mem.declare_unmodelled(SPAN.0, SPAN.1).unwrap();
    mem.declare_registers_with_record(
        &[(FILE, RegisterWord::UNKNOWN)],
        1,
        record_generation,
        Some(release_on_end),
    )
    .unwrap();
    mem.declare_register_owner(FILE, at_record).unwrap();
    store(&mut mem, 0).unwrap();
    let owned = mem.owned_in(0, 0x4000);
    assert!(owned.is_some());
    assert!(matches!(
        mem.apply_commit(range(WINDOW.real + 0x100, 4), &[0; 4]),
        Err(MemError::RegisterChangeUnsettled { .. })
    ));
    assert_eq!(mem.owned_in(0, 0x4000), owned);
}
