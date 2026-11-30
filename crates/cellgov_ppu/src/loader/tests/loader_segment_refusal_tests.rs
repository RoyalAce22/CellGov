//! A segment write that guest memory refuses is a named load error.

use cellgov_mem::{
    ByteRange, DmaView, DmaWindow, DmaWindowChange, GuestAddr, GuestMemory, MemError, PageSize,
    Region, RegisterExpiry, RegisterStore, RegisterWord, StagedWrite, StagingMemory,
};

use super::pt_load_tests::elf;
use crate::loader::{load_ppu_elf, LoadError};
use crate::state::PpuState;

const SPAN: (u64, u64) = (0x240_0381_0000, 0x1_0000);
const WORD: u64 = SPAN.0 + 0x10;

const WINDOW: DmaWindow = DmaWindow {
    bus: 1,
    device: 1,
    bus_address: 0xC000_0000,
    real: 0x1000,
    length: 0x1000,
};

/// A real address inside [`WINDOW`].
const INSIDE: u64 = WINDOW.real + 0x100;

/// A rule that takes a store of 1 only: it records the generation of
/// [`WINDOW`].
fn record(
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
    words[0] = RegisterWord::known(1);
    words[1] = RegisterWord::known(generation as u32);
    true
}

/// Settles no change that the record names.
fn refuse(words: &mut [RegisterWord], change: &cellgov_mem::RegisterChange<'_>) -> bool {
    let ended = change.ended;
    !(words[1].value != 0 && ended.contains(&u64::from(words[1].value)))
}

/// Memory whose one register file settles no write into the recorded
/// [`WINDOW`].
fn recorded_memory() -> GuestMemory {
    let mut mem = GuestMemory::from_regions(vec![Region::new(0, 0x4000, "main", PageSize::Page4K)])
        .expect("one region");
    mem.apply_dma_window_change(DmaWindowChange::Map(WINDOW))
        .expect("no register file is declared yet");
    mem.declare_unmodelled(SPAN.0, SPAN.1)
        .expect("a span outside the region");
    mem.declare_registers_with_record(
        &[(WORD, RegisterWord::UNKNOWN)],
        1,
        record,
        Some(refuse as RegisterExpiry),
    )
    .expect("an aligned word of the span");
    let mut store = StagingMemory::new();
    let word = ByteRange::new(GuestAddr::new(WORD), 4).expect("the word");
    store.stage(StagedWrite::new(word, &1u32.to_be_bytes()));
    assert_eq!(
        store.drain_into(&mut mem),
        Ok(1),
        "the store records the window"
    );
    mem
}

fn load_one(filesz: u64, memsz: u64) -> Result<(), LoadError> {
    let data = elf(&[(0x200, INSIDE, filesz, memsz)], 0x400);
    let mut mem = recorded_memory();
    load_ppu_elf(&data, &mut mem, &mut PpuState::new()).map(|_| ())
}

fn refusal_at(addr: u64) -> Result<(), LoadError> {
    Err(LoadError::SegmentWriteRefused {
        segment_index: 0,
        source: MemError::RegisterChangeUnsettled { real: WORD, addr },
    })
}

#[test]
fn a_segment_whose_file_bytes_no_register_file_settles_is_refused_by_name() {
    assert_eq!(load_one(8, 8), refusal_at(INSIDE));
}

#[test]
fn a_segment_whose_bss_no_register_file_settles_is_refused_by_name() {
    assert_eq!(load_one(0, 0x10), refusal_at(INSIDE));
}

/// The first segment and the second segment's file bytes lie outside
/// [`WINDOW`]; only the second segment's BSS, which starts at the
/// window's first byte, writes into it.
#[test]
fn a_refused_bss_names_its_own_segment_and_its_own_first_byte() {
    let data = elf(
        &[(0x200, 0x800, 8, 8), (0x300, WINDOW.real - 8, 8, 0x10)],
        0x400,
    );
    let mut mem = recorded_memory();
    assert_eq!(
        load_ppu_elf(&data, &mut mem, &mut PpuState::new()).map(|_| ()),
        Err(LoadError::SegmentWriteRefused {
            segment_index: 1,
            source: MemError::RegisterChangeUnsettled {
                real: WORD,
                addr: WINDOW.real,
            },
        })
    );
}
