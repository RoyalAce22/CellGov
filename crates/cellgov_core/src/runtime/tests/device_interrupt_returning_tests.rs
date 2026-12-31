//! A high line reaches a plug thread that holds the return of a
//! hypercall: the thread is runnable but has not stepped since the call. A
//! line of a tick after the decrementer deadline instead comes after the
//! thread's step with that return.
//!
//! Facts: `lv1.dispatch.interprocessor_interrupt.1`, `lv1.dispatch.interprocessor_interrupt.2`, `topic:lv1.dispatch.external_interrupt_handler`, `topic:lv1.dispatch.external_interrupt_raise`.

use super::*;

const OTHER_PLUG_BIT: u64 = 1 << 53;

/// The tick at which the decrementer ends the pause of thread 1.
const DEADLINE: u64 = 8;

/// Runs thread 1 to the return of a hypercall, with `msr` at its `sc`, and
/// gives it the high line from there on. Returns the finished run and what
/// thread 1 saw.
type Scenario = fn(u64) -> (Runtime, Shared);

/// Connects port 4 to plug 9 of thread 1, with no hypercall.
fn connect_port(rt: &mut Runtime) {
    let connected = InterruptChange::PlugConnect(EventReceivePort {
        id: PORT,
        connection: Some(key()),
        plug: THREAD_1_PLUG,
    });
    let constructed = InterruptChange::PortConstructed(EventReceivePort::new(PORT));
    for change in [constructed, connected] {
        rt.hypervisor
            .apply_change_unchecked(StateChange::from(change));
    }
}

/// A runtime of [`runtime_with`] whose thread 1 mask holds plugs 9 and 10.
fn runtime_with_both_plugs(files: &[(u64, RegisterWord)]) -> Runtime {
    let mut rt = runtime_with(files);
    let mask = ByteRange::new(GuestAddr::new(BITMAP + IRQ_MASK_OFFSET), 8).expect("a range");
    rt.memory
        .apply_commit(mask, &(PLUG_BIT | OTHER_PLUG_BIT).to_be_bytes())
        .expect("the mask");
    rt
}

/// Thread 1's own `script` commits its call while the line of `OUTLET`,
/// on plug 10, is high.
fn own_call(msr: u64, script: Vec<Step>, connected: bool) -> (Runtime, Shared) {
    let mut rt = runtime_with_both_plugs(&[(DEVICE, HIGH)]);
    rt.route_register_line(DEVICE, INTERRUPT);
    connect_port(&mut rt);
    if connected {
        bind(&mut rt, INTERRUPT, OUTLET, OTHER_PLUG);
    } else {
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
    let (_, thread_1) = spawn(&mut rt, 1, script, None, msr, SEND_SC + 4);
    run(&mut rt);
    (rt, thread_1)
}

fn own_plug_connect(msr: u64) -> (Runtime, Shared) {
    let args = [1, 1, u64::from(OTHER_PLUG), OUTLET, 0];
    own_call(msr, vec![call(SEND_SC, CONNECT_IRQ_PLUG_EXT, &args)], false)
}

fn own_send(msr: u64) -> (Runtime, Shared) {
    own_call(msr, vec![call(SEND_SC, SEND_EVENT_LOCALLY, &[PORT])], true)
}

/// Thread 0 runs `script` until thread 1's `pause` ends. The helper then
/// binds the outlet to the high line, and thread 0 steps before thread 1. That
/// step costs no time, so the line comes at the tick of the wake.
fn woken(msr: u64, script: Vec<Step>, deadlines: Vec<u64>) -> (Runtime, Shared) {
    let mut rt = runtime_with_both_plugs(&[(DEVICE, HIGH)]);
    rt.route_register_line(DEVICE, INTERRUPT);
    connect_port(&mut rt);
    let thread_1 = Shared::default();
    thread_1.borrow_mut().decrementer_deadlines = deadlines;
    spawn(
        &mut rt,
        0,
        script,
        Some(Rc::clone(&thread_1)),
        KERNEL_MSR,
        0,
    );
    let seen = Rc::clone(&thread_1);
    let unit = rt.register_unit_with(move |id| Thread {
        id,
        thread: 1,
        script: vec![call(SEND_SC, PAUSE, &[0])],
        next: 0,
        seen,
        other: None,
        msr,
        take_srr0: SEND_SC + 4,
    });
    for _ in 0..STEP_CAP {
        let ended = rt.registry.effective_status(unit) == Some(UnitStatus::Runnable);
        if thread_1.borrow().paused && ended {
            break;
        }
        let mut step = rt.step().expect("a step before the pause ends");
        rt.commit_step(&mut step).expect("commit");
    }
    assert!(rt.registry.has_syscall_return(unit));
    assert_eq!(thread_1.borrow().writes.len(), 1, "thread 1 stepped again");
    bind(&mut rt, INTERRUPT, OUTLET, OTHER_PLUG);
    let mut step = rt.step().expect("thread 0's step");
    rt.commit_step(&mut step).expect("commit");
    assert_eq!(thread_1.borrow().writes.len(), 1, "thread 1 stepped first");
    assert!(pending(&rt, OUTLET), "the line gave no event");
    run(&mut rt);
    (rt, thread_1)
}

fn woken_by_send(msr: u64) -> (Runtime, Shared) {
    let send = call(SEND_SC, SEND_EVENT_LOCALLY, &[PORT]);
    woken(msr, vec![Step::AwaitPause, send, Step::Idle(0)], vec![])
}

fn woken_by_decrementer(msr: u64) -> (Runtime, Shared) {
    // Thread 0 starts the waits at tick 1.
    let mut script = vec![Step::AwaitPause; DEADLINE as usize - 1];
    script.push(Step::Idle(0));
    woken(msr, script, vec![DEADLINE])
}

/// The decrementer ends the pause of thread 1 at [`DEADLINE`]. One step of
/// thread 0 starts before that tick and ends `past` ticks after it. The line
/// is high at the end of the step.
fn deadline_in_a_step(msr: u64, past: u64) -> (Runtime, Shared) {
    let mut rt = runtime_with_both_plugs(&[(DEVICE, HIGH)]);
    rt.route_register_line(DEVICE, INTERRUPT);
    // Thread 1 still runs when the step of thread 0 ends.
    let script = vec![call(SEND_SC, PAUSE, &[0]), Step::Idle(past + 1)];
    let (_, thread_1) = spawn(&mut rt, 1, script, None, msr, SEND_SC + 4);
    thread_1.borrow_mut().decrementer_deadlines = vec![DEADLINE];
    step(&mut rt);
    bind(&mut rt, INTERRUPT, OUTLET, OTHER_PLUG);
    let ticks = DEADLINE - rt.time().raw() + past;
    register(&mut rt, 0, vec![Step::Idle(ticks)], None);
    step(&mut rt);
    // A line at the deadline ends the pause itself. After the deadline, no
    // commit gives a line while the clock of thread 1 is behind, so thread 1
    // steps with its return before the line comes.
    for _ in 0..STEP_CAP {
        if pending(&rt, OUTLET) {
            break;
        }
        step(&mut rt);
    }
    let steps = if past == 0 { 1 } else { 2 };
    assert_eq!(thread_1.borrow().writes.len(), steps, "past {past}");
    run(&mut rt);
    let writes = thread_1.borrow().decrementer_writes.clone();
    assert_eq!(writes, [(0, DEADLINE)], "past {past}");
    (rt, thread_1)
}

fn line_after_the_deadline(msr: u64) -> (Runtime, Shared) {
    deadline_in_a_step(msr, 5)
}

fn line_at_the_deadline(msr: u64) -> (Runtime, Shared) {
    deadline_in_a_step(msr, 0)
}

/// Both lines are high in the sample that follows thread 1's `pause`.
fn two_lines(msr: u64) -> (Runtime, Shared) {
    let mut rt = runtime_with_both_plugs(&[(DEVICE, HIGH), (DEVICE + 4, HIGH)]);
    rt.route_register_line(DEVICE, INTERRUPT);
    rt.route_register_line(DEVICE + 4, OTHER_INTERRUPT);
    bind(&mut rt, INTERRUPT, OUTLET, THREAD_1_PLUG);
    bind(&mut rt, OTHER_INTERRUPT, OTHER_OUTLET, OTHER_PLUG);
    let script = vec![call(SEND_SC, PAUSE, &[0])];
    let (_, thread_1) = spawn(&mut rt, 1, script, None, msr, SEND_SC + 4);
    run(&mut rt);
    assert!(pending(&rt, OTHER_OUTLET));
    let shadow = rt.hypervisor().groups().interrupt().bitmaps().shadow(key());
    assert_eq!(shadow[0], PLUG_BIT | OTHER_PLUG_BIT);
    (rt, thread_1)
}

#[test]
fn a_high_line_interrupts_a_plug_thread_from_the_return_of_its_hypercall_on() {
    const RETURN: Option<ExternalRaiser> = Some(ExternalRaiser::Return);
    const HANDLER: Option<ExternalRaiser> = Some(ExternalRaiser::Handler);
    // The raiser of the one direct interrupt, the count of mediated takes,
    // and r11 and r12 at the return.
    type Taken = (Option<ExternalRaiser>, u32, (u64, u64));
    // A return that raised nothing leaves SRR0 and SRR1 in r11 and r12, and
    // the handler enters the vector [OFW-4.93 lv1 a:0x188C-0x18C0]. After a
    // return that entered the vector, or with EE clear, the handler sets
    // LPCR\[MER\] [OFW-4.93 lv1 a:0x187C]. The scripted thread takes the
    // mediated interrupt at its next step, as if the kernel set EE.
    let quiet = (0, KERNEL_MSR);
    let vector = (VECTOR, RAISED_MSR);
    let ee_off = (None, 1, (0, EE_OFF_MSR));
    //
    // A line that comes after the deadline waits for the thread's clock. The
    // thread steps with its return first, and the handler then enters the
    // vector. A line that comes at the deadline ends the pause itself, because
    // lv1 drains the external interrupts before it tests the decrementer.
    // Facts: `lv1.dispatch.interrupt_order.external_first`,
    // `lv1.dispatch.interrupt_order.pause_return`.
    let rows: [(&str, Scenario, u64, Taken); 12] = [
        ("connect", own_plug_connect, KERNEL_MSR, (HANDLER, 0, quiet)),
        ("connect", own_plug_connect, EE_OFF_MSR, ee_off),
        (
            "deadline, then line",
            line_after_the_deadline,
            KERNEL_MSR,
            (HANDLER, 0, quiet),
        ),
        (
            "deadline with line",
            line_at_the_deadline,
            KERNEL_MSR,
            (RETURN, 0, vector),
        ),
        (
            "decrementer",
            woken_by_decrementer,
            KERNEL_MSR,
            (HANDLER, 0, quiet),
        ),
        ("decrementer", woken_by_decrementer, EE_OFF_MSR, ee_off),
        ("own send", own_send, KERNEL_MSR, (RETURN, 1, vector)),
        ("own send", own_send, EE_OFF_MSR, ee_off),
        ("sent", woken_by_send, KERNEL_MSR, (RETURN, 1, vector)),
        ("sent", woken_by_send, EE_OFF_MSR, ee_off),
        ("two lines", two_lines, KERNEL_MSR, (RETURN, 1, vector)),
        ("two lines", two_lines, EE_OFF_MSR, ee_off),
    ];
    for (name, scenario, msr, (raiser, mediated_takes, (r11, r12))) in rows {
        let row = format!("{name} msr {msr:#x}");
        let (rt, thread_1) = scenario(msr);
        assert_eq!(rt.hypervisor().refusal(), None, "{row}");
        assert!(pending(&rt, OUTLET), "{row}");
        let seen = thread_1.borrow();
        assert_eq!(seen.raisers, Vec::from_iter(raiser), "{row}");
        assert_eq!(seen.interrupts, u32::from(raiser.is_some()), "{row}");
        assert_eq!(seen.mediated_takes, mediated_takes, "{row}");
        assert!(!seen.external && !seen.mediated, "{row}");
        let returned = &seen.writes[1];
        assert_eq!(
            &returned[returned.len() - 2..],
            &[(11, r11), (12, r12)],
            "{row}"
        );
    }
}
