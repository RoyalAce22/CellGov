//! The direct entry points refuse a change that a register file cannot
//! settle before they change anything, and the staging drain still lands
//! a write that each file settles.

use super::*;
use crate::{GuestAddr, PageSize, Region, StagedWrite, StagingMemory};

const SPAN: (u64, u64) = (0x240_0381_0000, 0x1_0000);
const WORD: u64 = SPAN.0 + 0x10;

const WINDOW: DmaWindow = DmaWindow {
    bus: 2,
    device: 3,
    bus_address: 0xC000_0000,
    real: 0x1000,
    length: 0x1000,
};

/// A real address inside [`WINDOW`].
const INSIDE: u64 = WINDOW.real + 0x100;

fn range(addr: u64, len: u64) -> ByteRange {
    ByteRange::new(GuestAddr::new(addr), len).unwrap()
}

/// A rule whose store of 1 makes the register word a known 1 and records
/// the generation of [`WINDOW`].
fn record(
    words: &mut [RegisterWord],
    _index: usize,
    store: RegisterStore,
    dma: DmaView<'_>,
) -> bool {
    let Some((_, generation)) =
        dma.window_generation(WINDOW.bus, WINDOW.device, WINDOW.bus_address)
    else {
        return false;
    };
    if store.value != 1 {
        return false;
    }
    words[0] = RegisterWord::known(1);
    words[1] = RegisterWord::known(generation as u32);
    true
}

/// Forgets the register word and empties the record when the record names
/// a generation of `ended`. Returns whether the record named one.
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

/// Settles a change that ends no generation, and the end of the first
/// generation that the memory gives. It refuses a generation that its
/// record does not name, so it breaks the contract of [`RegisterExpiry`].
fn first_generation_only(_words: &mut [RegisterWord], change: &crate::RegisterChange<'_>) -> bool {
    let ended = change.ended;
    ended.is_empty() || ended == [1]
}

/// A memory with [`WINDOW`] and one register file with `expiry`, after a
/// store of 1 records [`WINDOW`].
fn recorded(expiry: RegisterExpiry) -> GuestMemory {
    let mut mem =
        GuestMemory::from_regions(vec![Region::new(0, 0x4000, "main", PageSize::Page4K)]).unwrap();
    mem.apply_dma_window_change(DmaWindowChange::Map(WINDOW))
        .unwrap();
    mem.declare_unmodelled(SPAN.0, SPAN.1).unwrap();
    mem.declare_registers_with_record(&[(WORD, RegisterWord::UNKNOWN)], 1, record, Some(expiry))
        .unwrap();
    let mut staging = StagingMemory::new();
    staging.stage(StagedWrite::new(range(WORD, 4), &1u32.to_be_bytes()));
    assert_eq!(staging.drain_into(&mut mem), Ok(1));
    assert_eq!(mem.register_word(WORD), Some(RegisterWord::known(1)));
    mem
}

/// The guest-visible state that a refused change must keep.
#[derive(Debug, PartialEq, Eq)]
struct Snapshot {
    bytes: Vec<u8>,
    windows: Vec<(DmaWindow, u64)>,
    word: Option<RegisterWord>,
    hash: u64,
}

fn snapshot(mem: &GuestMemory) -> Snapshot {
    let view = mem.dma_view();
    Snapshot {
        bytes: mem.read(range(INSIDE, 4)).unwrap().to_vec(),
        windows: mem
            .dma_windows()
            .map(|w| {
                let generation = view.window_generation(w.bus, w.device, w.bus_address);
                (*w, generation.unwrap().1)
            })
            .collect(),
        word: mem.register_word(WORD),
        hash: mem.content_hash(),
    }
}

#[test]
fn apply_commit_into_a_window_the_file_cannot_settle_is_refused_and_changes_nothing() {
    let mut mem = recorded(refuse);
    let before = snapshot(&mem);
    assert_eq!(before.windows.len(), 1);
    assert_eq!(
        mem.apply_commit(range(INSIDE, 4), &[7; 4]),
        Err(MemError::RegisterChangeUnsettled {
            real: WORD,
            addr: INSIDE,
        })
    );
    assert_eq!(snapshot(&mem), before);
}

#[test]
fn a_window_change_the_file_cannot_settle_is_refused_and_changes_nothing() {
    let mut mem = recorded(refuse);
    let before = snapshot(&mem);
    assert_eq!(before.windows.len(), 1);
    let unmap = DmaWindowChange::Unmap {
        bus: 2,
        device: 3,
        bus_address: WINDOW.bus_address,
    };
    assert_eq!(
        mem.apply_dma_window_change(unmap),
        Err(MemError::RegisterWindowChangeUnsettled {
            real: WORD,
            bus: 2,
            device: 3,
        })
    );
    assert_eq!(snapshot(&mem), before);
}

#[test]
fn apply_commit_into_a_window_the_file_settles_lands_and_runs_the_expiry() {
    let mut mem = recorded(settle);
    let before = snapshot(&mem);
    assert_eq!(mem.apply_commit(range(INSIDE, 4), &[7; 4]), Ok(()));
    let after = snapshot(&mem);
    assert_eq!(after.bytes, [7; 4]);
    assert_eq!(after.word, Some(RegisterWord::UNKNOWN));
    assert_eq!(after.windows.len(), 1);
    assert_ne!(after.windows[0].1, before.windows[0].1);
}

#[test]
fn the_staging_drain_lands_a_settled_write_into_a_recorded_window() {
    let mut mem = recorded(settle);
    let before = snapshot(&mem);
    let mut staging = StagingMemory::new();
    staging.stage(StagedWrite::new(range(INSIDE, 4), &[7; 4]));
    assert_eq!(staging.drain_into(&mut mem), Ok(1));
    let after = snapshot(&mem);
    assert_eq!(after.bytes, [7; 4]);
    assert_eq!(after.word, Some(RegisterWord::UNKNOWN));
    assert_eq!(after.windows.len(), 1);
    assert_ne!(after.windows[0].1, before.windows[0].1);
}

#[test]
fn the_check_refuses_a_write_whose_renewed_generation_the_expiry_does_not_settle() {
    let mut mem = recorded(first_generation_only);
    let before = snapshot(&mem);
    let mut staging = StagingMemory::new();
    staging.stage(StagedWrite::new(range(INSIDE, 4), &[7; 4]));
    staging.stage(StagedWrite::new(range(INSIDE + 4, 4), &[7; 4]));
    assert_eq!(
        staging.drain_into(&mut mem),
        Err(MemError::RegisterChangeUnsettled {
            real: WORD,
            addr: INSIDE + 4,
        })
    );
    staging.clear();
    assert_eq!(snapshot(&mem), before);
}
