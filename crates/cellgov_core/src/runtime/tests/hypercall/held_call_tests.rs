//! A hypercall waits until no runnable clock is before it.

use cellgov_dma::{DmaCompletion, DmaDirection, DmaRequest};
use cellgov_ps3_abi::lv1::call::GET_LOGICAL_PPE_ID;
use cellgov_time::GuestTicks;
use cellgov_trace::{TraceReader, TraceRecord};

use super::*;

/// The number of the thread that stays behind.
const BEHIND: u8 = 2;

/// A call that reads and changes no interrupt state.
fn plain_call(ticks: u64) -> Step {
    Step::CallCosting(ticks, SEND_SC, [GET_LOGICAL_PPE_ID, 0, 0, 0, 0, 0, 0, 0, 0])
}

fn send(ticks: u64) -> Step {
    Step::CallCosting(
        ticks,
        SEND_SC,
        [SEND_EVENT_LOCALLY, PORT, 0, 0, 0, 0, 0, 0, 0],
    )
}

/// The unit and the tick of each hypercall, in the order in which the
/// hypervisor got them.
fn calls(rt: &Runtime) -> Vec<(u64, u64)> {
    TraceReader::new(rt.trace().bytes())
        .map(|record| record.expect("decode"))
        .filter_map(|record| match record {
            TraceRecord::HypercallEntered { unit, time, .. } => Some((unit.raw(), time.raw())),
            _ => None,
        })
        .collect()
}

/// Runs the setup of thread 1 in `rt`, and returns the tick of its end.
fn after_setup(rt: &mut Runtime, setup: usize) -> u64 {
    for _ in 0..setup {
        step(rt);
    }
    rt.time().raw()
}

#[test]
fn a_running_thread_takes_the_interrupt_of_a_call_at_its_first_boundary_from_the_call_on() {
    let mut rt = runtime(PLUG_BIT);
    let mut script = setup();
    script.extend([Step::Idle(5); 8]);
    let (unit, thread_1) = spawn(&mut rt, 1, script, None, KERNEL_MSR, 0);
    let start = after_setup(&mut rt, setup().len());
    // The first boundary at or after the call at 13 is the one at 15.
    register(&mut rt, 0, vec![send(13)], None);

    assert_eq!(take_tick(&mut rt, unit, &thread_1), start + 15);
    assert_eq!(thread_1.borrow().raisers, [ExternalRaiser::Handler]);
}

#[test]
fn a_decrementer_ends_the_pause_at_its_deadline_before_a_later_call_that_a_third_clock_passed() {
    // lv1 ends the pause at the deadline and gives no external interrupt
    // there. The send reaches the running thread.
    // Facts: `lv1.dispatch.decrementer_wake.3`, `lv1.interrupt.pause_step.3`.
    let mut rt = runtime(PLUG_BIT);
    let mut script = setup();
    script.push(call(SEND_SC, PAUSE, &[0]));
    script.extend([Step::Idle(4); 8]);
    let (unit, thread_1) = spawn(&mut rt, 1, script, None, KERNEL_MSR, 0);
    let pause_end = setup().len() as u64 + 1;
    thread_1.borrow_mut().decrementer_deadlines = vec![pause_end + 10];
    let start = after_setup(&mut rt, setup().len() + 1);
    assert_eq!(start, pause_end);
    register(&mut rt, BEHIND, vec![Step::Idle(5), Step::Idle(50)], None);
    register(&mut rt, 0, vec![send(20)], None);

    // The boundaries from the deadline on are 10, 14, 18 and 22.
    assert_eq!(take_tick(&mut rt, unit, &thread_1), start + 22);
    let thread_1 = thread_1.borrow();
    assert_eq!(thread_1.decrementer_writes, [(0, start + 10)]);
    assert_eq!(thread_1.raisers, [ExternalRaiser::Handler]);
}

#[test]
fn kept_calls_reach_the_hypervisor_by_tick_and_then_by_unit() {
    // Each row gives the scripts of the units from 1 on. In each row, unit 0
    // stays behind until the calls are kept.
    let rows = [
        // Unit 1 calls first, at the later tick.
        (
            vec![vec![plain_call(20)], vec![plain_call(15)]],
            3,
            vec![(2, 15), (1, 20)],
        ),
        // Unit 2 calls first, and both calls are at one tick.
        (
            vec![vec![Step::Idle(2), plain_call(18)], vec![plain_call(20)]],
            5,
            vec![(1, 20), (2, 20)],
        ),
        // Three calls at one tick take three firing passes there.
        (
            vec![vec![plain_call(20)]; 3],
            4,
            vec![(1, 20), (2, 20), (3, 20)],
        ),
    ];
    for (scripts, steps, order) in rows {
        let mut rt = runtime(0);
        let behind = vec![Step::Idle(1), Step::Idle(2), Step::Idle(100)];
        register(&mut rt, BEHIND, behind, None);
        for (thread, script) in (0..).zip(scripts) {
            register(&mut rt, thread, script, None);
        }
        for _ in 0..steps {
            step(&mut rt);
        }
        assert_eq!(calls(&rt), [], "{steps} steps keep the calls");
        for _ in 0..STEP_CAP {
            if calls(&rt).len() == order.len() {
                break;
            }
            step(&mut rt);
        }
        assert_eq!(calls(&rt), order);
        assert!(rt.held_inputs.is_empty());
    }
}

#[test]
fn a_kept_call_is_answered_in_the_commit_in_which_the_lagging_unit_parks_or_ends() {
    // A `pause` in mode 1 has no decrementer that ends it.
    let rows = [
        ("ends", vec![Step::Idle(1)], UnitStatus::Finished),
        (
            "parks",
            vec![Step::Idle(1), call(SEND_SC, PAUSE, &[1])],
            UnitStatus::Blocked,
        ),
    ];
    for (row, script, status) in rows {
        let parks = script.len() - 1;
        let mut rt = runtime(0);
        let (behind, _) = spawn(&mut rt, 1, script, None, KERNEL_MSR, 0);
        let (caller, _) = spawn(&mut rt, 0, vec![plain_call(20)], None, KERNEL_MSR, 0);
        assert_eq!(step(&mut rt), behind, "{row}");
        assert_eq!(step(&mut rt), caller, "{row}");
        assert_eq!(calls(&rt), [], "{row}");
        assert_eq!(rt.next_event_time(), Some(GuestTicks::new(20)), "{row}");

        assert_eq!(step(&mut rt), behind, "{row}");

        assert_eq!(rt.registry.effective_status(behind), Some(status), "{row}");
        assert_eq!(calls(&rt)[parks..], [(caller.raw(), 20)], "{row}");
        assert_eq!(rt.time(), GuestTicks::new(2), "{row}");
        assert_eq!(rt.next_event_time(), None, "{row}");
    }
}

#[test]
fn a_kept_call_finds_a_unit_that_a_transfer_of_its_tick_woke_at_that_tick() {
    let mut rt = runtime(0);
    let behind = vec![Step::Idle(1), Step::Idle(50)];
    let (behind, _) = spawn(&mut rt, BEHIND, behind, None, KERNEL_MSR, 0);
    let (issuer, _) = spawn(&mut rt, 1, vec![Step::Idle(5)], None, KERNEL_MSR, 0);
    let (caller, _) = spawn(&mut rt, 0, vec![plain_call(20)], None, KERNEL_MSR, 0);
    assert_eq!(step(&mut rt), behind);
    let mut wait = rt.step().expect("the wait");
    assert_eq!(wait.unit, issuer);
    wait.result.yield_reason = YieldReason::DmaWait;
    let range = |at| ByteRange::new(GuestAddr::new(at), 8).expect("a doubleword");
    let put = DmaRequest::new(DmaDirection::Put, range(0x100), range(0x200), issuer)
        .expect("equal-length ends");
    let landing = DmaCompletion::new(put, GuestTicks::new(20));
    rt.dma_queue.enqueue(landing, None);
    rt.commit_step(&mut wait).expect("commit");
    assert_eq!(step(&mut rt), caller);
    assert_eq!(calls(&rt), []);

    assert_eq!(step(&mut rt), behind);

    assert_eq!(calls(&rt), [(caller.raw(), 20)]);
    assert_eq!(rt.registry.clock(issuer), GuestTicks::new(20));
}

#[test]
fn a_restore_gives_back_a_kept_call_and_the_run_repeats() {
    let mut rt = runtime(0);
    register(&mut rt, BEHIND, vec![Step::Idle(1), Step::Idle(50)], None);
    register(&mut rt, 0, vec![plain_call(20)], None);
    step(&mut rt);
    let before = rt.sync_state_hash();
    step(&mut rt);
    let kept = rt.held_inputs.sync_term();
    assert_ne!(kept, 0);
    assert_ne!(rt.sync_state_hash(), before);
    let held_hash = rt.sync_state_hash();
    // The clocks also change the hash, so take the kept call alone away.
    let taken = std::mem::take(&mut rt.held_inputs);
    assert_ne!(rt.sync_state_hash(), held_hash);
    rt.held_inputs = taken;
    let snapshot = rt.snapshot();

    run(&mut rt);
    let first = (calls(&rt), rt.sync_state_hash());
    assert_eq!(first.0, [(1, 20)]);
    assert!(rt.held_inputs.is_empty());

    rt.restore_into(&snapshot);
    rt.set_scheduler(LowestClockScheduler::new());
    assert_eq!(rt.held_inputs.sync_term(), kept);
    assert_eq!(rt.sync_state_hash(), held_hash);
    run(&mut rt);
    assert_eq!((calls(&rt), rt.sync_state_hash()), first);
}

/// Selects the runnable unit with the highest id, and counts its choices.
struct HighestId(Rc<RefCell<usize>>);

impl Scheduler for HighestId {
    fn select_next(&mut self, registry: &UnitRegistry) -> Option<UnitId> {
        *self.0.borrow_mut() += 1;
        registry.runnable_ids().max()
    }
}

#[test]
fn a_scheduler_that_runs_the_caller_ahead_gets_the_answer_before_the_callers_step() {
    // Each row: the call, and whether its answer parks the caller. For a parked
    // caller, the scheduler chooses once more, and the other unit steps.
    let pause = Step::CallCosting(20, SEND_SC, [PAUSE, 1, 0, 0, 0, 0, 0, 0, 0]);
    for (kept, parks) in [(plain_call(20), false), (pause, true)] {
        let mut rt = runtime(0);
        let (behind, _) = spawn(&mut rt, BEHIND, vec![Step::Idle(1)], None, KERNEL_MSR, 0);
        let (caller, seen) = spawn(&mut rt, 0, vec![kept], None, KERNEL_MSR, 0);
        let choices = Rc::new(RefCell::new(0));
        rt.set_scheduler(HighestId(Rc::clone(&choices)));
        assert_eq!(step(&mut rt), caller, "parks {parks}");
        assert_eq!(calls(&rt), [], "parks {parks}");
        assert_eq!(rt.registry.clock(behind), GuestTicks::ZERO);

        let ran = step(&mut rt);

        let (next, chosen) = if parks { (behind, 3) } else { (caller, 2) };
        assert_eq!(ran, next, "parks {parks}");
        assert_eq!(*choices.borrow(), chosen, "parks {parks}");
        assert_eq!(calls(&rt), [(caller.raw(), 20)], "parks {parks}");
        if !parks {
            let seen = seen.borrow();
            assert!(!seen.writes[1].is_empty(), "the registers of the return");
        }
        assert!(rt.held_inputs.is_empty(), "parks {parks}");
        assert!(!rt.input_ahead, "parks {parks}");
    }
}
