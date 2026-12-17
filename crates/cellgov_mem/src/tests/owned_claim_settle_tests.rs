//! A register store that makes its device own bytes gives them as a write
//! to the expiry of each other register file, and the view of a rule sees
//! the owned bytes.

use super::*;
use crate::{GuestAddr, PageSize, Region, StagedWrite, StagingMemory};

const SPAN: (u64, u64) = (0x240_0381_0000, 0x1_0000);

/// The word of the file that reads and records one word of [`WINDOW`].
const RECORDER: u64 = SPAN.0 + 0x10;

/// The word of the file whose stored value names the bytes it owns.
const CLAIMANT: u64 = SPAN.0 + 0x20;

const WINDOW: DmaWindow = DmaWindow {
    bus: 1,
    device: 1,
    bus_address: 0xC000_0000,
    real: 0x1000,
    length: 0x1000,
};

/// The real address of the word that the recorder reads and records.
const READ: u64 = WINDOW.real + 0x100;

/// The number of bytes that the claimant owns.
const OWNED_LEN: u32 = 8;

fn range(addr: u64, len: u64) -> ByteRange {
    ByteRange::new(GuestAddr::new(addr), len).unwrap()
}

/// A rule whose store of 1 makes the word a known 1 and records the real
/// address of the word at [`READ`].
fn record_read(
    words: &mut [RegisterWord],
    _index: usize,
    store: RegisterStore,
    dma: DmaView<'_>,
) -> bool {
    let bus_address = WINDOW.bus_address + (READ - WINDOW.real);
    let Some(real) = dma.real_address(1, 1, bus_address) else {
        return false;
    };
    if store.value != 1 {
        return false;
    }
    words[0] = RegisterWord::known(1);
    words[1] = RegisterWord::known(real as u32);
    true
}

/// Forgets the recorded word when a write of the change writes a byte of
/// it. Returns whether `SETTLES` lets the file settle such a change.
fn forget_written<const SETTLES: bool>(
    words: &mut [RegisterWord],
    change: &crate::RegisterChange<'_>,
) -> bool {
    let start = u64::from(words[1].value);
    let rests = start != 0 && change.written.iter().any(|w| w.overlaps(range(start, 4)));
    if rests {
        words[0] = RegisterWord::UNKNOWN;
        words[1] = RegisterWord::known(0);
    }
    !rests || SETTLES
}

/// A rule that makes the record word the stored value.
fn take(words: &mut [RegisterWord], _: usize, store: RegisterStore, _: DmaView<'_>) -> bool {
    words[1] = RegisterWord::known(store.value);
    true
}

/// An expiry that settles no change.
fn refuse_all(_: &mut [RegisterWord], _: &crate::RegisterChange<'_>) -> bool {
    false
}

/// The [`OWNED_LEN`] bytes at the record word's value, while that word is
/// known, and no byte while it has no known bit.
fn at_record(words: &[RegisterWord]) -> OwnedBytes {
    let w = words[1];
    match w.known {
        u32::MAX => OwnedBytes::Range(range(u64::from(w.value), u64::from(OWNED_LEN))),
        0 => OwnedBytes::Nothing,
        _ => OwnedBytes::Unnamed,
    }
}

fn drain(mem: &mut GuestMemory, real: u64, value: u32) -> Result<usize, MemError> {
    let mut staging = StagingMemory::new();
    staging.stage(StagedWrite::new(range(real, 4), &value.to_be_bytes()));
    let drained = staging.drain_into(mem);
    staging.clear();
    drained
}

/// A memory with [`WINDOW`], a recorder whose expiry is `expiry` after
/// its store of 1 records [`READ`], and a claimant that owns no byte yet.
/// The claimant's own expiry settles no change.
fn recorded(expiry: crate::RegisterExpiry) -> GuestMemory {
    recorded_with(expiry, Some(refuse_all))
}

/// A memory as [`recorded`] makes it, with `claimant_expiry` as the expiry
/// of the claimant.
fn recorded_with(
    expiry: crate::RegisterExpiry,
    claimant_expiry: Option<crate::RegisterExpiry>,
) -> GuestMemory {
    let mut mem =
        GuestMemory::from_regions(vec![Region::new(0, 0x4000, "main", PageSize::Page4K)]).unwrap();
    mem.apply_dma_window_change(DmaWindowChange::Map(WINDOW))
        .unwrap();
    mem.declare_unmodelled(SPAN.0, SPAN.1).unwrap();
    mem.declare_registers_with_record(
        &[(RECORDER, RegisterWord::UNKNOWN)],
        1,
        record_read,
        Some(expiry),
    )
    .unwrap();
    mem.declare_registers_with_record(
        &[(CLAIMANT, RegisterWord::UNKNOWN)],
        1,
        take,
        claimant_expiry,
    )
    .unwrap();
    mem.declare_register_owner(CLAIMANT, at_record).unwrap();
    assert_eq!(drain(&mut mem, RECORDER, 1), Ok(1));
    assert_eq!(mem.register_word(RECORDER), Some(RegisterWord::known(1)));
    mem
}

#[test]
fn a_claim_of_a_recorded_byte_that_the_recorder_cannot_settle_refuses_the_store() {
    let mut mem = recorded(forget_written::<false>);
    let claim = READ as u32 + 2;
    assert!(!mem.register_store_accepted(CLAIMANT, claim, 0));
    assert_eq!(
        drain(&mut mem, CLAIMANT, claim),
        Err(MemError::RegisterChangeUnsettled {
            real: RECORDER,
            addr: CLAIMANT,
        })
    );
    assert_eq!(mem.owned_in(READ, 4), None);
    assert_eq!(mem.register_word(RECORDER), Some(RegisterWord::known(1)));
}

#[test]
fn a_claim_of_a_recorded_byte_lands_and_the_recorder_forgets_it() {
    let mut mem = recorded(forget_written::<true>);
    let claim = READ as u32 - 4;
    assert!(mem.register_store_accepted(CLAIMANT, claim, 0));
    assert_eq!(drain(&mut mem, CLAIMANT, claim), Ok(1));
    assert_eq!(mem.owned_in(READ, 4), Some((READ, CLAIMANT)));
    assert_eq!(mem.register_word(RECORDER), Some(RegisterWord::UNKNOWN));
}

#[test]
fn a_claim_after_a_write_of_its_batch_keeps_what_the_write_made_the_recorder_forget() {
    // The write of READ makes the recorder forget. The claim does not
    // overlap READ, so it must not give the recorder its installed record.
    let mut mem = recorded_with(forget_written::<true>, None);
    let claim = WINDOW.real + 0x200;
    let mut staging = StagingMemory::new();
    staging.stage(StagedWrite::new(range(READ, 4), &[0; 4]));
    staging.stage(StagedWrite::new(
        range(CLAIMANT, 4),
        &(claim as u32).to_be_bytes(),
    ));
    let drained = staging.drain_into(&mut mem);
    staging.clear();
    assert_eq!(drained, Ok(2));
    assert_eq!(mem.owned_in(claim, 4), Some((claim, CLAIMANT)));
    assert_eq!(mem.register_word(RECORDER), Some(RegisterWord::UNKNOWN));
}

#[test]
fn a_claim_beside_the_recorded_word_keeps_the_record() {
    for claim in [READ - u64::from(OWNED_LEN), READ + 4] {
        let mut mem = recorded(forget_written::<false>);
        let claim = claim as u32;
        assert!(
            mem.register_store_accepted(CLAIMANT, claim, 0),
            "{claim:#x}"
        );
        assert_eq!(drain(&mut mem, CLAIMANT, claim), Ok(1), "{claim:#x}");
        assert_eq!(
            mem.register_word(RECORDER),
            Some(RegisterWord::known(1)),
            "{claim:#x}"
        );
    }
}

#[test]
fn a_claim_that_no_window_overlaps_runs_no_expiry_of_the_other_file() {
    // The claims end at the window start and begin at the window end, so
    // no byte of either is a byte of the window. The recorder's expiry
    // settles no change, so it must not run.
    let claims = [
        WINDOW.real - u64::from(OWNED_LEN),
        WINDOW.real + WINDOW.length,
    ];
    assert_eq!(claims.len(), 2);
    for claim in claims {
        let mut mem = recorded(refuse_all);
        let claim = claim as u32;
        assert!(
            mem.register_store_accepted(CLAIMANT, claim, 0),
            "{claim:#x}"
        );
        assert_eq!(drain(&mut mem, CLAIMANT, claim), Ok(1), "{claim:#x}");
        assert_eq!(
            mem.register_word(RECORDER),
            Some(RegisterWord::known(1)),
            "{claim:#x}"
        );
    }
}

#[test]
fn a_store_that_leaves_the_owned_bytes_unchanged_claims_nothing() {
    // The first store claims the recorded word, so the recorder forgets
    // it. The recorder then records it again, and the same store changes
    // no owned byte, so the record stays.
    let mut mem = recorded(forget_written::<true>);
    let claim = READ as u32 - 4;
    assert_eq!(drain(&mut mem, CLAIMANT, claim), Ok(1));
    assert_eq!(mem.register_word(RECORDER), Some(RegisterWord::UNKNOWN));
    assert_eq!(drain(&mut mem, RECORDER, 1), Ok(1));
    assert_eq!(mem.register_word(RECORDER), Some(RegisterWord::known(1)));
    assert_eq!(drain(&mut mem, CLAIMANT, claim), Ok(1));
    assert_eq!(mem.register_word(RECORDER), Some(RegisterWord::known(1)));
}

#[test]
fn the_view_of_a_rule_sees_each_owned_byte_and_no_other() {
    let mut mem = recorded(forget_written::<false>);
    let claim = WINDOW.real + 0x200;
    assert!(!mem.dma_view().owned(claim, u64::from(OWNED_LEN)));
    assert_eq!(drain(&mut mem, CLAIMANT, claim as u32), Ok(1));
    let view = mem.dma_view();
    assert!(view.owned(claim, 1));
    assert!(view.owned(claim - 3, 4));
    assert!(view.owned(claim + u64::from(OWNED_LEN) - 1, 4));
    assert!(!view.owned(claim - 4, 4));
    assert!(!view.owned(claim + u64::from(OWNED_LEN), 4));
}
