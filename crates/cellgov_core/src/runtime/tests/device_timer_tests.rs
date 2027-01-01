//! An action of a device ends at its own tick, and the line that it raises
//! reaches the hypervisor at that tick.

use cellgov_mem::{RegisterTick, RegisterTimer, StagedWrite, StagingMemory};
use cellgov_sync::ReservedLine;
use cellgov_time::GuestTicks;

use super::*;

#[path = "device_timer_held_call_tests.rs"]
mod held_call;

#[path = "device_timer_mask_tests.rs"]
mod mask;

/// The guest time at which the action of the test device ends.
const END: u64 = 40;

/// The rule of the test device: a store starts an action that ends at the
/// guest time of its value. `words[1]` holds that time.
fn start(words: &mut [RegisterWord], _: usize, store: RegisterStore, _: DmaView<'_>) -> bool {
    words[1] = RegisterWord::known(store.value);
    true
}

fn next(words: &[RegisterWord]) -> Option<RegisterTick> {
    let end = words[1];
    (end.known != 0).then_some(RegisterTick(u64::from(end.value)))
}

/// The end of an action raises the line.
fn end(words: &mut [RegisterWord], _: RegisterTick) {
    words[0] = HIGH;
    words[1] = RegisterWord::UNKNOWN;
}

/// The end of an action leaves the line unknown.
fn end_with_unknown_line(words: &mut [RegisterWord], _: RegisterTick) {
    words.fill(RegisterWord::UNKNOWN);
}

/// Declares a device at `base` whose line routes to `interrupt`, and starts
/// its action, which ends at [`END`] with `end`.
fn start_action(
    rt: &mut Runtime,
    base: u64,
    interrupt: u64,
    end: fn(&mut [RegisterWord], RegisterTick),
) {
    let mem = &mut rt.memory;
    mem.declare_registers_with_line(&[(base, LOW)], 1, start, None, bit_0)
        .expect("the register file");
    mem.declare_register_timer(base, RegisterTimer { next, end })
        .expect("the timer");
    let mut staging = StagingMemory::new();
    let range = ByteRange::new(GuestAddr::new(base), 4).expect("a word");
    staging.stage(StagedWrite::new(range, &(END as u32).to_be_bytes()));
    staging.drain_into(mem).expect("the store");
    rt.route_register_line(base, interrupt);
}

/// A runtime whose device runs an action that ends at [`END`] with `end`.
fn runtime_with_action(end: fn(&mut [RegisterWord], RegisterTick)) -> Runtime {
    let mut rt = runtime_with(&[]);
    start_action(&mut rt, DEVICE, INTERRUPT, end);
    bind(&mut rt, INTERRUPT, OUTLET, THREAD_1_PLUG);
    rt
}

#[test]
fn the_end_of_a_device_s_action_wakes_the_plug_thread_at_the_tick_of_the_end() {
    // Each row: the steps of thread 0 while thread 1 is paused. A step that
    // passes the end does not move the wake.
    let rows: [(&str, Option<Vec<Step>>); 3] = [
        ("no runnable thread", None),
        ("a step ends before", Some(vec![Step::Idle(END - 1); 2])),
        ("a step passes the end", Some(vec![Step::Idle(END + 7); 2])),
    ];
    for (row, steps) in rows {
        let mut rt = runtime_with_action(end);
        if let Some(steps) = steps {
            register(&mut rt, 0, steps, None);
        }
        // A pause in mode 1 leaves the wake to the interrupt
        // [OFW-4.93 lv1 a:0x2C6924-0x2C692C]. The decrementer is negative,
        // so the return from the pause writes DEC = 0
        // [OFW-4.93 lv1 a:0x102C-0x1050] [OFW-4.93 lv1 a:0x1094-0x109C].
        let thread_1 = register(&mut rt, 1, vec![call(SEND_SC, PAUSE, &[1])], None);
        thread_1.borrow_mut().decrementer = 0x8000_0000;
        run_to_error(&mut rt);
        assert_eq!(rt.hypervisor().refusal(), None, "{row}");
        let seen = thread_1.borrow();
        assert_eq!(seen.interrupts, 1, "{row}");
        assert_eq!(seen.decrementer_writes, vec![(0, END)], "{row}");
        assert!(pending(&rt, OUTLET), "{row}");
        assert_eq!(rt.memory.next_register_action(), None, "{row}");
    }
}

#[test]
fn an_end_comes_before_the_decrementer_wake_of_its_tick() {
    let mut rt = runtime_with_action(end);
    let thread_1 = register(&mut rt, 1, vec![call(SEND_SC, PAUSE, &[0])], None);
    thread_1.borrow_mut().decrementer = u32::MAX >> 1;
    thread_1.borrow_mut().decrementer_deadlines = vec![END];
    let mut step = rt.step().expect("the pause");
    rt.commit_step(&mut step).expect("commit");

    let (_, wakes) = rt.fire_due_events(GuestTicks::new(END));

    // The interrupt ends the pause, so the decrementer has none to end.
    assert_eq!(wakes.len(), 0);
    let status = rt.registry.effective_status(step.unit);
    assert_eq!(status, Some(UnitStatus::Runnable));
    // The wake moves the thread's clock to the tick of the end.
    assert_eq!(rt.registry.clock(step.unit), GuestTicks::new(END));
    assert!(pending(&rt, OUTLET));
}

#[test]
fn the_unit_that_ran_last_loses_its_reservation_on_the_status_that_a_line_writes() {
    // Each row: what gives the high line at the commit of thread 0's step,
    // and whether the line is high from the start. A commit with an action
    // due does not take the fast path, which would leave the action running.
    let action = runtime_with_action(end);
    let mut fast = runtime_with_action(end);
    fast.set_mode(RuntimeMode::FaultDriven);
    fast.set_trivial_commit_fast_path(true);
    let high = runtime_with(&[(DEVICE, HIGH)]);
    let rows = [
        ("the end", action, false),
        ("the end, with the fast path allowed", fast, false),
        ("the sample", high, true),
    ];
    for (row, mut rt, high_at_start) in rows {
        // The interrupt goes to thread 1, so only the status write can cost
        // thread 0 its reservation.
        register(&mut rt, 1, vec![call(SEND_SC, PAUSE, &[1])], None);
        register(&mut rt, 0, vec![Step::Idle(END)], None);
        let mut step = rt.step().expect("the pause");
        rt.commit_step(&mut step).expect("commit");
        // A line that is already high would end the pause at its own commit.
        if high_at_start {
            rt.route_register_line(DEVICE, INTERRUPT);
            bind(&mut rt, INTERRUPT, OUTLET, THREAD_1_PLUG);
        }
        let paused = step.unit;
        let mut step = rt.step().expect("the step of thread 0");
        assert_ne!(step.unit, paused, "{row}");
        let line = ReservedLine::containing(BITMAP);
        rt.reservations_mut().insert_or_replace(step.unit, line);

        rt.commit_step(&mut step).expect("commit");

        assert_eq!(rt.hypervisor().refusal(), None, "{row}");
        assert!(pending(&rt, OUTLET), "{row}");
        assert!(!rt.reservations().is_held_by(step.unit), "{row}");
    }
}

#[test]
fn an_end_that_leaves_the_line_unknown_stops_the_run_with_the_device_refusal() {
    let mut rt = runtime_with_action(end_with_unknown_line);
    // A device at a higher address raises its line at the same tick. The
    // refused line ends the pass before it.
    start_action(&mut rt, DEVICE + 4, OTHER_INTERRUPT, end);
    bind(&mut rt, OTHER_INTERRUPT, OTHER_OUTLET, OTHER_PLUG);
    register(&mut rt, 1, vec![call(SEND_SC, PAUSE, &[1])], None);
    assert_eq!(run_to_error(&mut rt), StepError::HypercallRefused);
    assert_eq!(
        rt.hypervisor().refusal(),
        Some(HypercallRefusal::DeviceInterrupt {
            interrupt: INTERRUPT,
            what: cellgov_diag::Gap::not_modelled(cellgov_diag::System::Lv1, UNKNOWN_LINE),
        })
    );
    assert!(!pending(&rt, OTHER_OUTLET));
}
