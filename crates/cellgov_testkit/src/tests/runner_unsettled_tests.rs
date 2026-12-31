//! A DMA landing that a register file cannot settle ends the scenario run
//! by name.

use super::*;
use crate::world::{CountingUnit, DmaSubmitter};
use cellgov_core::UnsettledHostWrite;
use cellgov_mem::{
    ByteRange, DmaView, DmaWindow, DmaWindowChange, GuestAddr, RegisterStore, RegisterWord,
    StagedWrite, StagingMemory,
};
use cellgov_time::Budget;
use cellgov_trace::HostWriter;

/// An unmodelled span above the memory, with one register word in it.
const SPAN: (u64, u64) = (0x240_0381_0000, 0x1_0000);
const WORD: u64 = SPAN.0 + 0x10;

const WINDOW: DmaWindow = DmaWindow {
    bus: 1,
    device: 1,
    bus_address: 0xC000_0000,
    real: 0x1000,
    length: 0x1000,
};

/// The source of the DMA put, outside [`WINDOW`], and its destination
/// inside it.
const SOURCE: u64 = 0x100;
const INSIDE: u64 = WINDOW.real + 0x100;

fn range(addr: u64, len: u64) -> ByteRange {
    ByteRange::new(GuestAddr::new(addr), len).expect("in-range test address")
}

/// A rule that takes a store of 1 only: it makes the register word a known
/// 1 and records the generation of [`WINDOW`].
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

/// Settles no change that ends the generation its record names.
fn refuse(words: &mut [RegisterWord], change: &cellgov_mem::RegisterChange<'_>) -> bool {
    let ended = change.ended;
    !(words[1].value != 0 && ended.contains(&u64::from(words[1].value)))
}

/// Maps [`WINDOW`] and declares one register file whose record names its
/// generation and whose expiry refuses to end it.
fn seed(mem: &mut GuestMemory) {
    mem.apply_dma_window_change(DmaWindowChange::Map(WINDOW))
        .expect("no register file is declared yet");
    mem.declare_unmodelled(SPAN.0, SPAN.1)
        .expect("a span outside the memory");
    mem.declare_registers_with_record(&[(WORD, RegisterWord::UNKNOWN)], 1, record, Some(refuse))
        .expect("an aligned word of the span");
    let mut store = StagingMemory::new();
    store.stage(StagedWrite::new(range(WORD, 4), &1u32.to_be_bytes()));
    assert_eq!(store.drain_into(mem), Ok(1), "the store records the window");
}

#[test]
fn a_dma_landing_that_no_register_file_settles_ends_the_run_as_host_write_unsettled() {
    let fixture = ScenarioFixture::builder()
        .memory_size(0x4000)
        .budget(Budget::new(1))
        .max_steps(50)
        .seed_memory(seed)
        .register(|rt| {
            rt.register_unit_with(|id| {
                DmaSubmitter::new(id, range(SOURCE, 4), range(INSIDE, 4), vec![0xAB; 4])
            });
            rt.register_unit_with(|id| CountingUnit::new(id, 40));
        })
        .build();
    let result = run(fixture);
    assert_eq!(
        result.outcome,
        ScenarioOutcome::HostWriteUnsettled(UnsettledHostWrite {
            writer: HostWriter::DmaCompletion,
            space: AddressSpaceId::BOOT,
            addr: INSIDE,
            register_file: WORD,
            owners: 1,
        })
    );
    let inside = INSIDE as usize;
    assert_eq!(
        result.final_memory[inside..inside + 4],
        [0; 4],
        "the refused landing wrote no byte"
    );
}
