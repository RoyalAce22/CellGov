//! The drain probe of the run's MFC exception ends where a drain ends: at
//! a transfer whose landing a register file cannot settle.

use cellgov_dma::{
    DmaCompletion, DmaDirection, DmaRequest, InvalidMfcCommand, MfcCommandError, MfcParameters,
};
use cellgov_event::UnitId;
use cellgov_mem::{
    ByteRange, DmaView, DmaWindow, DmaWindowChange, GuestAddr, GuestMemory, PageSize, Region,
    RegisterExpiry, RegisterStore, RegisterWord, StagedWrite, StagingMemory,
};
use cellgov_time::{Budget, GuestTicks};

use crate::runtime::state::Runtime;
use crate::runtime::StepError;

const SPAN: (u64, u64) = (0x240_0381_0000, 0x1_0000);
const WORD: u64 = SPAN.0 + 0x10;

const WINDOW: DmaWindow = DmaWindow {
    bus: 1,
    device: 1,
    bus_address: 0xC000_0000,
    real: 0x1000,
    length: 0x1000,
};

/// A real address inside [`WINDOW`], and one outside every window.
const INSIDE: u64 = WINDOW.real + 0x100;
const PLAIN: u64 = 0x3000;

/// The source of the put, outside [`WINDOW`].
const SOURCE: u64 = 0x100;

const ISSUER: UnitId = UnitId::new(0);

const REFUSED: InvalidMfcCommand = InvalidMfcCommand {
    word: 0x20,
    params: MfcParameters {
        lsa: 0x100,
        eah: 0,
        eal: 0x2000,
        size: 3,
        tag: 1,
    },
    error: MfcCommandError::SizeUnaligned(3),
};

fn range(addr: u64, len: u64) -> ByteRange {
    ByteRange::new(GuestAddr::new(addr), len).expect("in-range test address")
}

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

/// A runtime whose queue holds a put from [`SOURCE`] to `to` that
/// completes at tick 10, then a refused command of the same issuer at
/// tick 20. A register file settles no write into the recorded
/// [`WINDOW`].
fn queued(to: u64) -> Runtime {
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
    store.stage(StagedWrite::new(range(WORD, 4), &1u32.to_be_bytes()));
    assert_eq!(
        store.drain_into(&mut mem),
        Ok(1),
        "the store records the window"
    );
    let mut rt = Runtime::new(mem, Budget::new(100), 100);
    let put = DmaRequest::new(DmaDirection::Put, range(SOURCE, 8), range(to, 8), ISSUER)
        .expect("a put between two mapped, disjoint ranges");
    rt.dma_queue
        .enqueue(DmaCompletion::new(put, GuestTicks::new(10)), None);
    rt.dma_queue
        .enqueue_invalid(GuestTicks::new(20), ISSUER, REFUSED);
    rt
}

#[test]
fn a_refused_command_behind_a_held_put_is_no_exception_at_a_drain() {
    let mut rt = queued(INSIDE);

    assert_eq!(rt.mfc_exception_at_drain(), None);

    let _ = rt.fire_due_events(GuestTicks::new(1_000));
    assert_eq!(rt.landed_refusal(), Some(StepError::HostWriteUnsettled));
    assert_eq!(rt.take_mfc_exception(), None, "the drain agrees");
}

#[test]
fn a_refused_command_behind_a_settled_put_is_the_exception_at_a_drain() {
    let rt = queued(PLAIN);

    let exception = rt
        .mfc_exception_at_drain()
        .expect("the drain reaches the command");

    assert_eq!((exception.unit, exception.command), (ISSUER, REFUSED));
}
