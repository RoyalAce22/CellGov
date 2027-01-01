//! A device line waits until no runnable clock is before the tick of the commit
//! that raised it.

use cellgov_diag::{Gap, System};
use cellgov_dma::{DmaCompletion, DmaDirection, DmaRequest};
use cellgov_lv1::ThreadInterrupt;
use cellgov_mem::RegisterRule;
use cellgov_ps3_abi::lv1::call::GET_LOGICAL_PPE_ID;
use cellgov_time::GuestTicks;

use super::super::spu_interrupt_order::{
    outlet as spu_outlet, runtime_with_masked_stop, start_spu,
};
use super::*;

#[path = "device_interrupt_earlier_reader_tests.rs"]
mod earlier_reader;

/// The number of the thread that stays behind. It has no plug.
const BEHIND: u8 = 2;

/// The rule of a test register file: the word takes each store.
fn store_word(words: &mut [RegisterWord], index: usize, store: RegisterStore, _: DmaView) -> bool {
    words[index] = RegisterWord {
        value: store.value,
        known: u32::MAX,
    };
    true
}

/// A runtime of [`runtime_with`] whose one routed line is low, and whose
/// register takes stores. The outlet of the line is on `plug` of thread 1.
fn runtime_with_low_line(plug: Option<u8>) -> Runtime {
    let mut rt = runtime_with(&[]);
    rt.memory
        .declare_registers_with_line(&[(DEVICE, LOW)], 0, store_word, None, bit_0)
        .expect("the register file");
    rt.route_register_line(DEVICE, INTERRUPT);
    match plug {
        Some(plug) => bind(&mut rt, INTERRUPT, OUTLET, plug),
        None => bind_with_no_plug(&mut rt),
    }
    rt
}

/// Has the hypervisor hold [`OUTLET`] bound to [`INTERRUPT`], on no plug.
fn bind_with_no_plug(rt: &mut Runtime) {
    for change in [
        InterruptChange::OutletConstructed(EventReceivePort::new(OUTLET)),
        InterruptChange::OutletBound(IoIrqBinding {
            interrupt: INTERRUPT,
            outlet: OUTLET,
        }),
    ] {
        rt.hypervisor
            .apply_change_unchecked(StateChange::from(change));
    }
}

/// Commits one step of `unit` that also stores `word` to the device.
fn step_with_store(rt: &mut Runtime, unit: UnitId, word: u32) {
    step_with_store_at(rt, unit, DEVICE, word);
}

/// Commits one step of `unit` that also stores `word` to the register at `at`.
fn step_with_store_at(rt: &mut Runtime, unit: UnitId, at: u64, word: u32) {
    let mut step = rt.step().expect("a step");
    assert_eq!(step.unit, unit);
    step.effects.push(Effect::shared_write(
        ByteRange::new(GuestAddr::new(at), 4).expect("a word"),
        WritePayload::from_slice(&word.to_be_bytes()),
        unit,
        GuestTicks::ZERO,
    ));
    rt.commit_step(&mut step).expect("commit");
}

#[test]
fn a_running_thread_takes_a_line_at_its_first_boundary_from_the_rise_on() {
    let mut rt = runtime_with_low_line(Some(THREAD_1_PLUG));
    let (raiser, _) = spawn(&mut rt, 0, vec![Step::Idle(13)], None, KERNEL_MSR, 0);
    let (unit, thread_1) = spawn(&mut rt, 1, vec![Step::Idle(5); 8], None, KERNEL_MSR, 0);
    step_with_store(&mut rt, raiser, 1);

    assert_eq!(take_tick(&mut rt, unit, &thread_1), 15);
    assert_eq!(thread_1.borrow().raisers, [ExternalRaiser::Handler]);
}

#[test]
fn a_decrementer_ends_the_pause_at_its_deadline_before_a_later_line_that_a_third_clock_passed() {
    // lv1 ends the pause at the deadline and gives no external interrupt
    // there. The line reaches the running thread.
    // Facts: `lv1.dispatch.decrementer_wake.3`, `lv1.interrupt.pause_step.3`.
    let mut rt = runtime_with_low_line(Some(THREAD_1_PLUG));
    let mut script = vec![call(SEND_SC, PAUSE, &[0])];
    script.extend([Step::Idle(4); 8]);
    let (unit, thread_1) = spawn(&mut rt, 1, script, None, KERNEL_MSR, 0);
    thread_1.borrow_mut().decrementer_deadlines = vec![11];
    assert_eq!(step(&mut rt), unit);
    // The other clocks start at the end of the `pause`, at 1.
    let behind = vec![Step::Idle(5), Step::Idle(50)];
    let (behind, _) = spawn(&mut rt, BEHIND, behind, None, KERNEL_MSR, 0);
    let (raiser, _) = spawn(&mut rt, 0, vec![Step::Idle(20)], None, KERNEL_MSR, 0);
    assert_eq!(step(&mut rt), behind);
    step_with_store(&mut rt, raiser, 1);

    // The boundaries from the deadline on are 11, 15, 19 and 23.
    assert_eq!(take_tick(&mut rt, unit, &thread_1), 23);
    let thread_1 = thread_1.borrow();
    assert_eq!(thread_1.decrementer_writes, [(0, 11)]);
    assert_eq!(thread_1.raisers, [ExternalRaiser::Handler]);
}

#[test]
fn a_kept_line_gives_its_event_wherever_the_commit_that_lowers_it_ends() {
    // Each row gives the tick at which the lagging unit lowers the line that
    // rose at 20.
    for lowered in [9, 20, 30] {
        let mut rt = runtime_with_low_line(Some(THREAD_1_PLUG));
        let script = vec![Step::Idle(1), Step::Idle(lowered - 1), Step::Idle(50)];
        let (behind, _) = spawn(&mut rt, BEHIND, script, None, KERNEL_MSR, 0);
        let (raiser, _) = spawn(&mut rt, 0, vec![Step::Idle(20)], None, KERNEL_MSR, 0);
        let paused = vec![call(SEND_SC, PAUSE, &[1])];
        let (_, thread_1) = spawn(&mut rt, 1, paused, None, KERNEL_MSR, 0);
        thread_1.borrow_mut().decrementer = u32::MAX >> 1;
        assert_eq!(step(&mut rt), behind);
        step_with_store(&mut rt, raiser, 1);
        step(&mut rt);
        assert_eq!(rt.next_event_time(), Some(GuestTicks::new(20)));

        step_with_store(&mut rt, behind, 0);
        while rt.registry.clock(behind).raw() < 50 {
            step(&mut rt);
        }

        assert!(pending(&rt, OUTLET), "lowered at {lowered}");
        assert!(rt.held_inputs.is_empty(), "lowered at {lowered}");
        assert_eq!(rt.hypervisor().refusal(), None, "lowered at {lowered}");
    }
}

#[test]
fn a_second_rise_before_the_tick_of_a_kept_line_gives_its_event_at_its_own_tick() {
    // The line rises at 20, and the runtime keeps it. The lagging unit then
    // lowers the line at 9 and raises it again at 12.
    let mut rt = runtime_with_low_line(Some(THREAD_1_PLUG));
    let script = [1, 8, 3, 50].map(Step::Idle).to_vec();
    let (behind, _) = spawn(&mut rt, BEHIND, script, None, KERNEL_MSR, 0);
    let (raiser, _) = spawn(&mut rt, 0, vec![Step::Idle(20)], None, KERNEL_MSR, 0);
    let paused = vec![call(SEND_SC, PAUSE, &[1])];
    let (paused, thread_1) = spawn(&mut rt, 1, paused, None, KERNEL_MSR, 0);
    thread_1.borrow_mut().decrementer = u32::MAX >> 1;
    assert_eq!(step(&mut rt), behind);
    step_with_store(&mut rt, raiser, 1);
    assert_eq!(step(&mut rt), paused);

    step_with_store(&mut rt, behind, 0);
    assert!(!pending(&rt, OUTLET));
    step_with_store(&mut rt, behind, 1);

    assert_eq!(rt.time(), GuestTicks::new(12));
    assert!(pending(&rt, OUTLET));
    assert_eq!(rt.hypervisor().refusal(), None);
}

#[test]
fn a_kept_line_that_a_later_step_lowered_gives_its_event_after_an_earlier_commit() {
    // The line rises at 20 and falls at 30. The commit of the lagging unit at 5
    // does not touch the device.
    let mut rt = runtime_with_low_line(Some(THREAD_1_PLUG));
    let script = vec![Step::Idle(1), Step::Idle(4), Step::Idle(50)];
    let (behind, _) = spawn(&mut rt, BEHIND, script, None, KERNEL_MSR, 0);
    let (raiser, _) = spawn(&mut rt, 0, vec![Step::Idle(20)], None, KERNEL_MSR, 0);
    let (lowerer, _) = spawn(&mut rt, 3, vec![Step::Idle(30)], None, KERNEL_MSR, 0);
    let paused = vec![call(SEND_SC, PAUSE, &[1])];
    let (paused, thread_1) = spawn(&mut rt, 1, paused, None, KERNEL_MSR, 0);
    thread_1.borrow_mut().decrementer = u32::MAX >> 1;
    assert_eq!(step(&mut rt), behind);
    step_with_store(&mut rt, raiser, 1);
    step_with_store(&mut rt, lowerer, 0);
    assert_eq!(step(&mut rt), paused);

    assert_eq!(step(&mut rt), behind);
    assert_eq!(rt.time(), GuestTicks::new(5));
    assert_eq!(rt.next_event_time(), Some(GuestTicks::new(20)));
    assert_eq!(step(&mut rt), behind);

    assert!(pending(&rt, OUTLET));
    assert_eq!(rt.hypervisor().refusal(), None);
}

/// The rule of a test register file: each store leaves the word unknown.
fn lose_word(words: &mut [RegisterWord], index: usize, _: RegisterStore, _: DmaView) -> bool {
    words[index] = RegisterWord::UNKNOWN;
    true
}

#[test]
fn a_kept_line_goes_before_the_lines_of_a_commit_at_its_tick() {
    // Both steps end at 20. The kept line has the higher address, so a sample
    // of both lines gives it last. The kept line is unknown and stops the run,
    // and no line of the commit at 20 gives an event after that. Each row gives
    // the rule of the register at the lower address, whose line that commit
    // makes unknown or high. The outlet of that line is on no plug.
    let rows: [(&str, RegisterRule); 2] = [("unknown", lose_word), ("high", store_word)];
    for (row, rule) in rows {
        let mut rt = runtime_with(&[]);
        let files: [(u64, u64, RegisterRule); 2] = [
            (DEVICE, INTERRUPT, rule),
            (DEVICE + 4, OTHER_INTERRUPT, lose_word),
        ];
        for (base, interrupt, rule) in files {
            rt.memory
                .declare_registers_with_line(&[(base, LOW)], 0, rule, None, bit_0)
                .expect("the register file");
            rt.route_register_line(base, interrupt);
        }
        bind_with_no_plug(&mut rt);
        bind(&mut rt, OTHER_INTERRUPT, OTHER_OUTLET, OTHER_PLUG);
        let script = vec![Step::Idle(1), Step::Idle(19), Step::Idle(50)];
        let (behind, _) = spawn(&mut rt, BEHIND, script, None, KERNEL_MSR, 0);
        let (raiser, _) = spawn(&mut rt, 0, vec![Step::Idle(20)], None, KERNEL_MSR, 0);
        assert_eq!(step(&mut rt), behind, "{row}");
        step_with_store_at(&mut rt, raiser, DEVICE + 4, 1);
        assert_eq!(rt.hypervisor().refusal(), None, "{row}");

        step_with_store_at(&mut rt, behind, DEVICE, 1);

        assert_eq!(rt.time(), GuestTicks::new(20), "{row}");
        assert_eq!(
            rt.hypervisor().refusal(),
            Some(HypercallRefusal::DeviceInterrupt {
                interrupt: OTHER_INTERRUPT,
                what: Gap::not_modelled(System::Lv1, UNKNOWN_LINE),
            }),
            "{row}"
        );
        assert!(!pending(&rt, OUTLET), "{row}");
    }
}

/// Adds a low line on [`OTHER_PLUG`] that each store makes unknown, which stops
/// the run at its event.
fn add_line_that_a_store_loses(rt: &mut Runtime) {
    declare_files(rt, &[]);
    rt.memory
        .declare_registers_with_line(&[(DEVICE, LOW)], 0, lose_word, None, bit_0)
        .expect("the register file");
    rt.route_register_line(DEVICE, INTERRUPT);
    bind(rt, INTERRUPT, OUTLET, OTHER_PLUG);
}

const LINE_REFUSED: HypercallRefusal = HypercallRefusal::DeviceInterrupt {
    interrupt: INTERRUPT,
    what: Gap::not_modelled(System::Lv1, UNKNOWN_LINE),
};

#[test]
fn a_kept_line_goes_before_the_interrupt_of_an_spu_step_that_commits_at_its_tick() {
    let mut rt = runtime_with_masked_stop();
    add_line_that_a_store_loses(&mut rt);
    let (raiser, _) = spawn(&mut rt, 0, vec![Step::Idle(20)], None, KERNEL_MSR, 0);
    let spu = start_spu(&mut rt, 20);
    step_with_store(&mut rt, raiser, 1);
    assert_eq!(rt.hypervisor().refusal(), None);

    assert_eq!(step(&mut rt), spu);

    assert_eq!(rt.time(), GuestTicks::new(20));
    assert_eq!(rt.hypervisor().refusal(), Some(LINE_REFUSED));
    assert!(!pending(&rt, spu_outlet()));
}

#[test]
fn no_transfer_or_call_of_a_tick_follows_a_kept_line_of_that_tick_that_stops_the_run() {
    // All at 20: a kept line with no outlet, the kept line that stops the run,
    // a kept hypercall and, in one row, a transfer. The runtime gives both
    // lines, and then neither the transfer nor the call. With no transfer, no
    // other event of the tick delays the call.
    for transfer in [true, false] {
        let mut rt = runtime(PLUG_BIT);
        let bitmap = InterruptChange::BitmapRegistered(IrqStateBitmapRegistration {
            key: key(),
            lpar_address: BITMAP,
        });
        rt.hypervisor.apply_change_unchecked(bitmap.into());
        add_line_that_a_store_loses(&mut rt);
        rt.memory
            .declare_registers_with_line(&[(DEVICE + 4, LOW)], 0, store_word, None, bit_0)
            .expect("the register file");
        rt.route_register_line(DEVICE + 4, OTHER_INTERRUPT);
        let script = vec![Step::Idle(1), Step::Idle(50)];
        let (behind, _) = spawn(&mut rt, BEHIND, script, None, KERNEL_MSR, 0);
        let (first, _) = spawn(&mut rt, 3, vec![Step::Idle(20)], None, KERNEL_MSR, 0);
        let (raiser, _) = spawn(&mut rt, 0, vec![Step::Idle(20)], None, KERNEL_MSR, 0);
        let plain = [GET_LOGICAL_PPE_ID, 0, 0, 0, 0, 0, 0, 0, 0];
        let script = vec![Step::CallCosting(20, SEND_SC, plain)];
        let (caller, _) = spawn(&mut rt, 1, script, None, KERNEL_MSR, 0);
        assert_eq!(step(&mut rt), behind);
        step_with_store_at(&mut rt, first, DEVICE + 4, 1);
        step_with_store(&mut rt, raiser, 1);
        assert_eq!(step(&mut rt), caller);
        let range = |at| ByteRange::new(GuestAddr::new(at), 8).expect("a doubleword");
        if transfer {
            let put = DmaRequest::new(DmaDirection::Put, range(0x100), range(0x200), raiser)
                .expect("equal-length ends");
            let landing = DmaCompletion::new(put, GuestTicks::new(20));
            rt.dma_queue.enqueue(landing, Some(vec![0x5A; 8]));
        }

        assert_eq!(step(&mut rt), behind, "transfer {transfer}");

        let refusal = rt.hypervisor().refusal();
        assert_eq!(refusal, Some(LINE_REFUSED), "transfer {transfer}");
        let bytes = rt.memory.read(range(0x200)).expect("the bytes");
        assert_eq!(bytes.as_ref(), [0; 8], "transfer {transfer}");
        let answered = rt.registry.has_syscall_return(caller);
        assert!(!answered, "transfer {transfer}");
    }
}

#[test]
fn an_spu_interrupt_waits_only_behind_a_clock_and_takes_no_kept_line_of_a_later_tick_along() {
    // The line rises at 10 while a thread is at 1, so the runtime keeps it. A
    // commit at 20 then has the SPU interrupts of each row due. Each row gives
    // whether a thread is behind 20, and those interrupts.
    const INTERRUPTS: (u64, usize) = (7, 2);
    let rows: [(bool, &[(u64, usize)]); 3] =
        [(true, &[INTERRUPTS]), (true, &[]), (false, &[INTERRUPTS])];
    for (behind, due) in rows {
        let row = format!("behind {behind}, due {due:?}");
        let mut rt = runtime_with_low_line(Some(THREAD_1_PLUG));
        // Thread 1 takes the line's interrupt, and is at 20 already.
        let script = vec![Step::Idle(20), Step::Idle(50)];
        let (running, _) = spawn(&mut rt, 1, script, None, KERNEL_MSR, 0);
        let script = vec![Step::Idle(1), Step::Idle(50)];
        let other = behind.then(|| spawn(&mut rt, BEHIND, script, None, KERNEL_MSR, 0).0);
        let (raiser, _) = spawn(&mut rt, 0, vec![Step::Idle(10)], None, KERNEL_MSR, 0);
        assert_eq!(step(&mut rt), running, "{row}");
        if let Some(other) = other {
            assert_eq!(step(&mut rt), other, "{row}");
        }
        step_with_store(&mut rt, raiser, 1);
        // The raiser is at 20 too.
        rt.time = GuestTicks::new(20);
        rt.registry.set_clock(raiser, rt.time);
        let lines = rt.held_inputs.sync_term();

        let kept = rt.keep_spu_interrupts_behind_earlier_events(
            raiser,
            due.to_vec(),
            &mut Default::default(),
        );

        assert_eq!(kept, behind, "{row}");
        let holds = rt.held_inputs.holds_spu_interrupt(7, 2);
        assert_eq!(holds, behind && !due.is_empty(), "{row}");
        assert_eq!(pending(&rt, OUTLET), !behind, "{row}");
        if due.is_empty() {
            assert_eq!(rt.held_inputs.sync_term(), lines, "{row}");
        }
    }
}

/// The expiry of a test register file: each write into a DMA window makes the
/// word high.
#[cfg(debug_assertions)]
fn raise_word(words: &mut [RegisterWord], _: &cellgov_mem::RegisterChange<'_>) -> bool {
    words[0] = HIGH;
    true
}

/// A runtime whose one routed line is low until a write into its main storage
/// lands.
#[cfg(debug_assertions)]
fn runtime_with_line_that_a_write_raises() -> Runtime {
    let mut rt = runtime_with(&[]);
    rt.memory
        .declare_registers_with_line(&[(DEVICE, LOW)], 0, no_store, Some(raise_word), bit_0)
        .expect("the register file");
    // An expiry runs only for a write into a DMA window.
    let window = cellgov_mem::DmaWindow {
        bus: 1,
        device: 1,
        bus_address: 0xC000_0000,
        real: 0,
        length: 0x0037_0000,
    };
    rt.memory
        .apply_dma_window_change(cellgov_mem::DmaWindowChange::Map(window))
        .expect("the window");
    rt.route_register_line(DEVICE, INTERRUPT);
    rt
}

#[test]
#[cfg(debug_assertions)]
#[should_panic(expected = "an event of tick 20 changed a device line")]
fn an_event_that_changes_a_device_line_is_a_broken_invariant() {
    let mut rt = runtime_with_line_that_a_write_raises();
    let (unit, _) = spawn(&mut rt, 0, vec![Step::Idle(20)], None, KERNEL_MSR, 0);
    let range = |at| ByteRange::new(GuestAddr::new(at), 8).expect("a doubleword");
    let put = DmaRequest::new(DmaDirection::Put, range(0x100), range(0x200), unit)
        .expect("equal-length ends");
    let landing = DmaCompletion::new(put, GuestTicks::new(20));
    rt.dma_queue.enqueue(landing, Some(vec![0x5A; 8]));
    step(&mut rt);
}

#[test]
fn an_interrupt_finds_a_unit_that_an_event_of_its_tick_woke_at_that_tick() {
    // A transfer completes before the display event of its tick, and it wakes
    // its issuer with no clock sync.
    let mut rt = runtime_with_low_line(None);
    let (issuer, _) = spawn(&mut rt, BEHIND, vec![Step::Idle(1)], None, KERNEL_MSR, 0);
    let (running, _) = spawn(&mut rt, 1, vec![Step::Idle(1)], None, KERNEL_MSR, 0);
    rt.registry.sync_clocks(GuestTicks::new(8));
    rt.registry.set_status_override(issuer, UnitStatus::Blocked);
    rt.registry.sync_clocks(GuestTicks::new(8));
    rt.registry.set_clock(running, GuestTicks::new(16));
    rt.time = GuestTicks::new(16);
    rt.registry
        .set_status_override(issuer, UnitStatus::Runnable);

    rt.interrupt_running_thread(&ThreadInterrupt {
        thread: 1,
        external: None,
        clears_decrementer: false,
    });

    assert_eq!(rt.registry.clock(issuer), GuestTicks::new(16));
}

#[test]
fn a_kept_call_brings_the_lines_of_its_own_tick_and_no_later_line() {
    // Thread 1 connects its plug at 20. The line rises in the step of the call,
    // and the step of the lagging unit lowers it at 30. Or it rises in the step
    // of the lagging unit.
    let connect = [
        CONNECT_IRQ_PLUG_EXT,
        1,
        1,
        u64::from(THREAD_1_PLUG),
        OUTLET,
        0,
        0,
        0,
        0,
    ];
    for own in [true, false] {
        let mut rt = runtime_with_low_line(None);
        let behind = vec![Step::Idle(1), Step::Idle(29), Step::Idle(50)];
        let (behind, _) = spawn(&mut rt, BEHIND, behind, None, KERNEL_MSR, 0);
        let script = vec![
            Step::CallCosting(20, SEND_SC, connect),
            Step::Idle(1),
            Step::Idle(50),
        ];
        let (caller, _) = spawn(&mut rt, 1, script, None, KERNEL_MSR, 0);
        assert_eq!(step(&mut rt), behind);
        if own {
            step_with_store(&mut rt, caller, 1);
            step_with_store(&mut rt, behind, 0);
        } else {
            assert_eq!(step(&mut rt), caller);
            step_with_store(&mut rt, behind, 1);
        }

        assert!(rt.registry.has_syscall_return(caller), "own {own}");
        assert_eq!(pending(&rt, OUTLET), own, "own {own}");
        for _ in 0..3 {
            step(&mut rt);
        }
        assert!(pending(&rt, OUTLET), "own {own}");
        assert_eq!(rt.hypervisor().refusal(), None, "own {own}");
    }
}
