//! While the runtime holds a run-stopping refusal, an SPU thread's exit
//! lands none of its transfers and wakes no joiner. An exit whose own
//! landing reaches a held transfer wakes no joiner either.

use cellgov_exec::UnitStatus;
use cellgov_lv1::HypercallRequest;
use cellgov_mem::{
    ByteRange, DmaView, DmaWindow, DmaWindowChange, GuestAddr, GuestMemory, PageSize, Region,
    RegisterExpiry, RegisterStore, RegisterWord, StagedWrite, StagingMemory,
};
use cellgov_time::GuestTicks;

use super::exit_dma_tests::{exiting_group, exiting_group_in, queue_put};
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

/// A real address inside [`WINDOW`].
const INSIDE: u64 = WINDOW.real + 0x100;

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

/// Settles no change that the record names.
fn refuse(words: &mut [RegisterWord], change: &cellgov_mem::RegisterChange<'_>) -> bool {
    let ended = change.ended;
    !(words[1].value != 0 && ended.contains(&u64::from(words[1].value)))
}

/// Memory that maps [`WINDOW`] and holds one register file that settles
/// no write into the recorded window, so a put to [`INSIDE`] is held.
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

/// The thread has puts to 0x200, [`INSIDE`] and 0x400 queued in that
/// order; its exit lands the first, and the second latches the refusal.
fn exit_into_a_held_transfer(code: u32) {
    let (mut rt, spu, joiner) = exiting_group_in(recorded_memory(), code);
    queue_put(&mut rt, spu, INSIDE);
    queue_put(&mut rt, spu, 0x400);
    assert_eq!(rt.landed_refusal(), None);
    let stopped = rt.registry.get(spu).and_then(|u| u.stop_registers());

    let landed = rt.settle_finished_unit(spu, stopped);

    assert_eq!(rt.landed_refusal(), Some(StepError::HostWriteUnsettled));
    assert_eq!(
        landed
            .iter()
            .map(|(c, _)| (c.issuer(), c.destination().start().raw()))
            .collect::<Vec<_>>(),
        [(spu, 0x200)],
        "only the put ahead of the held one lands"
    );
    let bytes = rt.memory().as_bytes();
    assert_eq!(bytes[0x200], 0xAB);
    assert_eq!(bytes[INSIDE as usize], 0, "the held put lands nothing");
    assert_eq!(bytes[0x400], 0, "nothing behind the held put lands");
    assert_eq!(
        rt.dma_queue.len(),
        3,
        "the held put, the next and the bystander's"
    );
    assert_eq!(
        rt.registry.effective_status(joiner),
        Some(UnitStatus::Blocked),
        "the join does not return"
    );
}

#[test]
fn a_thread_exit_whose_landing_latches_a_refusal_wakes_no_joiner() {
    exit_into_a_held_transfer(0x102);
}

#[test]
fn a_group_exit_whose_landing_latches_a_refusal_wakes_no_joiner() {
    exit_into_a_held_transfer(0x101);
}

fn exit_after_refusal(code: u32) {
    let (mut rt, spu, joiner) = exiting_group(code);
    // Neither copy of lv1call.h lists 5.
    rt.hypervisor.dispatch(&HypercallRequest {
        unit: joiner,
        number: 5,
        inputs: [0; 8],
        pc: 0,
        lr: 0,
        thread: None,
        problem_state: false,
        tick: GuestTicks::ZERO,
        time_base: 0,
    });
    assert_eq!(rt.landed_refusal(), Some(StepError::HypercallRefused));
    let stopped = rt.registry.get(spu).and_then(|u| u.stop_registers());

    let landed = rt.settle_finished_unit(spu, stopped);

    assert!(landed.is_empty(), "{landed:?}");
    assert_eq!(rt.dma_queue.len(), 2, "both puts stay queued");
    assert_eq!(rt.memory().as_bytes()[0x200], 0, "the thread's put waits");
    assert_eq!(
        rt.registry.effective_status(joiner),
        Some(UnitStatus::Blocked),
        "the join does not return"
    );
}

#[test]
fn a_thread_exit_after_a_held_refusal_lands_nothing_and_wakes_no_joiner() {
    exit_after_refusal(0x102);
}

#[test]
fn a_group_exit_after_a_held_refusal_lands_nothing_and_wakes_no_joiner() {
    exit_after_refusal(0x101);
}
