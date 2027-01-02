//! The snapshot of the running threads reads each decrementer at the
//! run's time base, where that time base is past the thread's tick.

use std::rc::Rc;

use cellgov_effects::Effect;
use cellgov_event::UnitId;
use cellgov_exec::{ExecutionContext, ExecutionStepResult, ExecutionUnit, UnitStatus, YieldReason};
use cellgov_lv1::{PausedThreadState, RunningThread, RunningThreads};
use cellgov_ps3_abi::lv1::call::{
    CONFIGURE_IRQ_STATE_BITMAP, CONNECT_IRQ_PLUG_EXT, CONSTRUCT_EVENT_RECEIVE_PORT,
    SEND_EVENT_LOCALLY,
};
use cellgov_time::{Budget, GuestTicks, InstructionCost};

use super::{
    call, registers_at, registry, run, running_threads, runtime, Log, Shared, Step, Thread, BITMAP,
    EE_CLEAR_MSR, EE_SET_MSR, PLUG, PORT, RECORD_SC, SEND_SC,
};

/// The tick of the signalling call.
const CALL_TICK: u64 = 0x10;

/// The highest time base that a unit read before the call: past
/// [`CALL_TICK`].
const RUN_TIME_BASE: u64 = 0x40;

#[test]
fn a_thread_reads_its_decrementer_at_the_run_s_time_base_where_that_one_is_later() {
    // A thread's next read gets no less than the run's time base, so its
    // decrementer in the snapshot reads that time base. The tick of the
    // snapshot stays the one of the call.
    let (registry, _) = registry();
    let at_run_time_base =
        registers_at(RUN_TIME_BASE as u32, RUN_TIME_BASE).map(|registers| RunningThread {
            tick: GuestTicks::new(CALL_TICK),
            ..registers
        });
    assert_eq!(
        running_threads(
            &registry,
            &PausedThreadState::default(),
            GuestTicks::new(CALL_TICK),
            RUN_TIME_BASE
        ),
        RunningThreads([at_run_time_base, at_run_time_base])
    );
}

/// The time base that the reader reads in its one step: past
/// [`super::DEC_AT_ZERO`], so a scripted thread's decrementer there is negative.
const READER_TIME_BASE: u64 = 0x8000_0000;

/// A unit with no PPE hardware thread that reads [`READER_TIME_BASE`] in
/// its one step and then finishes.
#[derive(Clone)]
struct Reader {
    id: UnitId,
    stepped: bool,
}

impl ExecutionUnit for Reader {
    type Snapshot = ();
    fn unit_id(&self) -> UnitId {
        self.id
    }
    fn status(&self) -> UnitStatus {
        if self.stepped {
            UnitStatus::Finished
        } else {
            UnitStatus::Runnable
        }
    }
    fn time_base_read(&self) -> Option<u64> {
        self.stepped.then_some(READER_TIME_BASE)
    }
    fn run_until_yield(
        &mut self,
        _budget: Budget,
        _ctx: &ExecutionContext<'_>,
        _effects: &mut Vec<Effect>,
    ) -> ExecutionStepResult {
        self.stepped = true;
        ExecutionStepResult::yielded(YieldReason::Finished, InstructionCost::new(1))
    }
    fn snapshot(&self) {}
}

#[test]
fn a_send_after_another_unit_read_a_later_time_base_reads_the_target_s_decrementer_there() {
    // The runtime hands the signalling hypercall the run's time base. The
    // reader's read puts that time base past the target's decrementer, so
    // the target's next read finds the decrementer negative, and lv1's
    // handler writes DEC = 0 there [OFW-4.93 lv1 a:0x1B88-0x1BA0].
    let mut rt = runtime();
    rt.register_unit_with(|id| Reader { id, stepped: false });
    let thread_1 = Shared::default();
    let seen = Rc::clone(&thread_1);
    rt.register_unit_with(move |id| Thread {
        id,
        thread: 1,
        script: vec![
            call(SEND_SC, CONFIGURE_IRQ_STATE_BITMAP, &[1, 1, BITMAP]),
            call(RECORD_SC, CONSTRUCT_EVENT_RECEIVE_PORT, &[]),
            call(SEND_SC, CONNECT_IRQ_PLUG_EXT, &[1, 1, PLUG, PORT, 0]),
            Step::Spin,
            Step::Spin,
            Step::Spin,
        ],
        next: 0,
        seen,
        other: None,
        log: Log::default(),
        msr: EE_CLEAR_MSR,
    });
    let other = Rc::clone(&thread_1);
    rt.register_unit_with(move |id| Thread {
        id,
        thread: 0,
        script: vec![Step::AwaitReady, call(SEND_SC, SEND_EVENT_LOCALLY, &[PORT])],
        next: 0,
        seen: Shared::default(),
        other: Some(other),
        log: Log::default(),
        msr: EE_SET_MSR,
    });
    run(&mut rt);
    assert_eq!(rt.hypervisor().refusal(), None);
    let thread_1 = thread_1.borrow();
    // The scripted decrementer stays negative after a write, so the return of
    // each of the target's three calls writes DEC = 0 too
    // [OFW-4.93 lv1 a:0x102C-0x1050] [OFW-4.93 lv1 a:0x1094-0x109C].
    assert_eq!(thread_1.decrementer_writes, [(0, READER_TIME_BASE); 4]);
    assert!(thread_1.mediated, "the handler sets LPCR[MER]");
}
