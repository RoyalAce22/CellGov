//! The validation of a staged batch judges each written byte that a
//! register file's record holds, also for a write into a window that an
//! earlier write of the batch renewed. The apply runs the expiry for that
//! write, so a refusal there must come from the validation.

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

/// The real address of the word that a store of 1 reads and records.
const READ: u64 = WINDOW.real + 0x100;

/// A real address in [`WINDOW`] that the record does not hold.
const MISSED: u64 = WINDOW.real + 0x200;

fn range(addr: u64, len: u64) -> ByteRange {
    ByteRange::new(GuestAddr::new(addr), len).unwrap()
}

/// A rule whose store of 1 reads the word at [`READ`] through [`WINDOW`],
/// makes the register word a known 1 and records the real address of the
/// word that it read.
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

/// Forgets the register word and refuses the change when a write of the
/// change writes a byte of the recorded word.
fn refuse_written(words: &mut [RegisterWord], change: &crate::RegisterChange<'_>) -> bool {
    let start = u64::from(words[1].value);
    let rests = start != 0 && change.written.iter().any(|w| w.overlaps(range(start, 4)));
    if rests {
        words[0] = RegisterWord::UNKNOWN;
        words[1] = RegisterWord::known(0);
    }
    !rests
}

/// A memory with [`WINDOW`] and one register file with
/// [`refuse_written`], after a store of 1 records the word at [`READ`].
fn recorded() -> GuestMemory {
    let mut mem =
        GuestMemory::from_regions(vec![Region::new(0, 0x4000, "main", PageSize::Page4K)]).unwrap();
    mem.apply_dma_window_change(DmaWindowChange::Map(WINDOW))
        .unwrap();
    mem.declare_unmodelled(SPAN.0, SPAN.1).unwrap();
    mem.declare_registers_with_record(
        &[(WORD, RegisterWord::UNKNOWN)],
        1,
        record_read,
        Some(refuse_written),
    )
    .unwrap();
    let mut staging = StagingMemory::new();
    staging.stage(StagedWrite::new(range(WORD, 4), &1u32.to_be_bytes()));
    assert_eq!(staging.drain_into(&mut mem), Ok(1));
    assert_eq!(mem.register_word(WORD), Some(RegisterWord::known(1)));
    mem
}

#[test]
fn a_recorded_byte_written_after_an_earlier_write_renewed_its_window_refuses_the_batch() {
    let mut mem = recorded();
    let mut staging = StagingMemory::new();
    staging.stage(StagedWrite::new(range(MISSED, 4), &[7; 4]));
    staging.stage(StagedWrite::new(range(READ, 4), &[7; 4]));
    assert_eq!(
        staging.drain_into(&mut mem),
        Err(MemError::RegisterChangeUnsettled {
            real: WORD,
            addr: READ,
        })
    );
    assert_eq!(mem.read(range(MISSED, 4)).unwrap().to_vec(), [0; 4]);
    assert_eq!(mem.read(range(READ, 4)).unwrap().to_vec(), [0; 4]);
    assert_eq!(mem.register_word(WORD), Some(RegisterWord::known(1)));
    staging.clear();
}

#[test]
fn two_writes_into_one_window_that_miss_the_record_land_and_keep_the_word() {
    let mut mem = recorded();
    let mut staging = StagingMemory::new();
    staging.stage(StagedWrite::new(range(MISSED, 4), &[7; 4]));
    staging.stage(StagedWrite::new(range(MISSED + 4, 4), &[7; 4]));
    assert_eq!(staging.drain_into(&mut mem), Ok(2));
    assert_eq!(mem.read(range(MISSED, 8)).unwrap().to_vec(), [7; 8]);
    assert_eq!(mem.register_word(WORD), Some(RegisterWord::known(1)));
}
