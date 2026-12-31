//! A second send reaches a thread after lv1 entered its vector and before
//! the thread runs. lv1's handler finds EE clear there and sets LPCR\[MER\].
//! The thread's take of the first interrupt keeps LPCR\[MER\].
//!
//! Facts: `topic:lv1.dispatch.external_interrupt_raise`, `lv1.dispatch.external_interrupt_handler.8`.

use std::rc::Rc;

use cellgov_exec::ExternalRaiser;
use cellgov_lv1::{EventReceivePort, InterruptChange, IrqStateBitmapKey, StateChange};
use cellgov_ps3_abi::lv1::call::{PAUSE, SEND_EVENT_LOCALLY};

use super::{
    call, register, run, runtime, setup, Shared, Step, Thread, KERNEL_MSR, PLUG_BIT, PORT,
    RAISED_MSR, SEND_SC, VECTOR,
};

const OTHER_PORT: u64 = 30;

/// Plug 10 is bit 63 - 10 of status doubleword 0 (`plug_status_bit`).
const OTHER_PLUG: u8 = 10;
const OTHER_PLUG_BIT: u64 = 1 << 53;

#[test]
fn a_second_send_before_the_woken_thread_runs_gives_it_a_mediated_interrupt_after_the_direct_one() {
    // The first send wakes paused thread 1. Its return enters the vector and
    // gives r11 and r12 the vector and its MSR. The second send costs no time
    // and thread 0 has the lower unit id, so it comes at the tick of the wake,
    // before thread 1 runs. The scripted thread takes
    // the mediated interrupt at the step after the direct one, as if the
    // kernel set EE again.
    let mut rt = runtime(PLUG_BIT | OTHER_PLUG_BIT);
    let thread_1 = Shared::default();
    let sends = vec![
        Step::AwaitPause,
        call(SEND_SC, SEND_EVENT_LOCALLY, &[PORT]),
        Step::CallCosting(
            0,
            SEND_SC,
            [SEND_EVENT_LOCALLY, OTHER_PORT, 0, 0, 0, 0, 0, 0, 0],
        ),
    ];
    let thread_0 = register(&mut rt, 0, sends, Some(Rc::clone(&thread_1)));
    let mut script = setup();
    script.push(call(SEND_SC, PAUSE, &[0]));
    let seen = Rc::clone(&thread_1);
    rt.register_unit_with(move |id| Thread {
        id,
        thread: 1,
        script,
        next: 0,
        seen,
        other: None,
        msr: KERNEL_MSR,
        take_srr0: 0,
    });
    for change in [
        InterruptChange::PortConstructed(EventReceivePort::new(OTHER_PORT)),
        InterruptChange::PlugConnect(EventReceivePort {
            id: OTHER_PORT,
            connection: Some(IrqStateBitmapKey {
                ppe_id: 1,
                thread: 1,
            }),
            plug: OTHER_PLUG,
        }),
    ] {
        rt.hypervisor
            .apply_change_unchecked(StateChange::from(change));
    }
    run(&mut rt);
    assert_eq!(rt.hypervisor().refusal(), None);
    assert_eq!(thread_0.borrow().interrupts, 0);
    let thread_1 = thread_1.borrow();
    assert_eq!((thread_1.interrupts, thread_1.mediated_takes), (1, 1));
    assert_eq!(thread_1.raisers, vec![ExternalRaiser::Return]);
    assert_eq!((thread_1.vector_entries, thread_1.resumes), (1, 0));
    assert!(!thread_1.external);
    assert!(!thread_1.mediated);
    assert_eq!(thread_1.writes.len(), 7);
    let after_pause = &thread_1.writes[4];
    assert_eq!(
        &after_pause[after_pause.len() - 2..],
        &[(11, VECTOR), (12, RAISED_MSR)]
    );
}
