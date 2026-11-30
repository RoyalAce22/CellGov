//! No timer wake runs after a run-stopping refusal that the same firing
//! pass latched, and each wake that did not run stays queued under its
//! own key.

use cellgov_dma::{DmaDirection, DmaRequest};
use cellgov_effects::Effect;
use cellgov_event::UnitId;
use cellgov_exec::{
    ExecutionContext, ExecutionStepResult, ExecutionUnit, LocalDiagnostics, UnitStatus, YieldReason,
};
use cellgov_lv1::HypercallRequest;
use cellgov_mem::{
    ByteRange, DmaView, DmaWindow, DmaWindowChange, GuestAddr, GuestMemory, PageSize, Region,
    RegisterExpiry, RegisterStore, RegisterWord, StagedWrite, StagingMemory,
};
use cellgov_time::{Budget, GuestTicks, InstructionCost};

use crate::runtime::types::RuntimeMode;
use crate::runtime::{Runtime, StepError};
use crate::timer_queue::TimerWakeKind;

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

/// The source of the DMA put, outside [`WINDOW`].
const SOURCE: u64 = 0x100;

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

/// Settles no change that the record names.
fn refuse(words: &mut [RegisterWord], change: &cellgov_mem::RegisterChange<'_>) -> bool {
    let ended = change.ended;
    !(words[1].value != 0 && ended.contains(&u64::from(words[1].value)))
}

/// A runtime whose memory maps [`WINDOW`] and holds one register file
/// that settles no write into the recorded window.
fn recorded() -> Runtime {
    let mut mem = GuestMemory::from_regions(vec![Region::new(0, 0x4000, "main", PageSize::Page4K)])
        .expect("one region");
    mem.apply_commit(range(SOURCE, 8), &[0xAB; 8])
        .expect("the source lies in the region");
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
    rt.set_mode(RuntimeMode::FullTrace);
    rt
}

/// Enqueues one 8-byte put from [`SOURCE`] to [`INSIDE`] and parks on it.
#[derive(Clone)]
struct PutWaiter {
    id: UnitId,
}

impl ExecutionUnit for PutWaiter {
    type Snapshot = ();

    fn unit_id(&self) -> UnitId {
        self.id
    }

    fn status(&self) -> UnitStatus {
        UnitStatus::Runnable
    }

    fn run_until_yield(
        &mut self,
        budget: Budget,
        _ctx: &ExecutionContext<'_>,
        effects: &mut Vec<Effect>,
    ) -> ExecutionStepResult {
        let request = DmaRequest::new(
            DmaDirection::Put,
            range(SOURCE, 8),
            range(INSIDE, 8),
            self.id,
        )
        .expect("a put between two mapped, disjoint ranges");
        effects.push(Effect::DmaEnqueue {
            request,
            payload: None,
        });
        ExecutionStepResult {
            yield_reason: YieldReason::DmaWait,
            consumed_cost: InstructionCost::new(budget.raw()),
            local_diagnostics: LocalDiagnostics::empty(),
            fault: None,
            syscall_args: None,
        }
    }

    fn snapshot(&self) {}
}

/// A unit that is parked from the start and never runs.
#[derive(Clone)]
struct Parked {
    id: UnitId,
}

impl ExecutionUnit for Parked {
    type Snapshot = ();

    fn unit_id(&self) -> UnitId {
        self.id
    }

    fn status(&self) -> UnitStatus {
        UnitStatus::Blocked
    }

    fn run_until_yield(
        &mut self,
        _budget: Budget,
        _ctx: &ExecutionContext<'_>,
        _effects: &mut Vec<Effect>,
    ) -> ExecutionStepResult {
        unreachable!("a parked unit is never selected")
    }

    fn snapshot(&self) {}
}

#[test]
fn a_sleep_due_with_a_put_that_latches_an_unsettled_write_stays_queued() {
    let mut rt = recorded();
    let issuer = rt.register_unit_with(|id| PutWaiter { id });
    let sleeper = rt.register_unit_with(|id| Parked { id });
    let mut put = rt.step().expect("the put step");
    assert_eq!(put.unit, issuer);
    rt.commit_step(&mut put).expect("the put commits");
    let landing = rt
        .dma_queue
        .next_event_time()
        .expect("the put waits for its completion");
    assert_eq!(
        rt.timer_wakes
            .insert(landing, sleeper, TimerWakeKind::Sleep),
        None
    );
    let queued = rt.timer_wakes.sync_partial();
    assert_eq!(rt.landed_refusal(), None, "the pass latches the refusal");

    let (due, timer_due) = rt.fire_due_events(landing);

    assert!(due.is_empty(), "the refused put lands nothing: {due:?}");
    assert_eq!(rt.landed_refusal(), Some(StepError::HostWriteUnsettled));
    assert!(timer_due.is_empty(), "{timer_due:?}");
    assert!(rt.timer_wakes.contains(sleeper));
    assert_eq!(rt.timer_wakes.peek_deadline(), Some(landing));
    assert_eq!(rt.timer_wakes.sync_partial(), queued);
}

#[test]
fn wakes_due_while_the_hypervisor_holds_a_refusal_stay_queued_under_their_own_keys() {
    let mut rt = recorded();
    let first = rt.register_unit_with(|id| Parked { id });
    let second = rt.register_unit_with(|id| Parked { id });
    let tick = GuestTicks::new(5);
    assert_eq!(
        rt.timer_wakes.insert(tick, first, TimerWakeKind::Sleep),
        None
    );
    assert_eq!(
        rt.timer_wakes.insert(tick, second, TimerWakeKind::Sleep),
        None
    );
    let queued = rt.timer_wakes.sync_partial();
    // Neither copy of lv1call.h lists 5.
    rt.hypervisor.dispatch(&HypercallRequest {
        unit: first,
        number: 5,
        inputs: [0; 8],
        pc: 0,
        lr: 0,
        thread: None,
        problem_state: false,
        tick: GuestTicks::ZERO,
    });
    assert_eq!(rt.landed_refusal(), Some(StepError::HypercallRefused));
    rt.time = tick;

    let fired = rt.fire_timer_wakes();

    assert!(fired.is_empty(), "{fired:?}");
    assert_eq!(rt.timer_wakes.len(), 2);
    assert_eq!(rt.timer_wakes.sync_partial(), queued);
    assert_eq!(
        rt.timer_wakes
            .pop_due(tick)
            .iter()
            .map(|wake| wake.unit)
            .collect::<Vec<_>>(),
        [first, second]
    );
}
