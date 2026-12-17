//! While the runtime holds a run-stopping refusal, an SPU thread's
//! interrupt mailbox is not served.

use cellgov_exec::OutMailboxes;
use cellgov_lv1::HypercallRequest;
use cellgov_ps3_abi::lv2::spu::user_event;
use cellgov_time::GuestTicks;

use super::tests::started;
use crate::runtime::StepError;

const PORT: u32 = 3;
const DATA3: u32 = 0xCAFE_BABE;

#[test]
fn a_throw_after_a_held_refusal_sends_no_event_and_reads_no_mailbox() {
    let word = user_event::THROW | PORT << user_event::PORT_SHIFT;
    let (mut rt, spu, caller, queue) = started(word);
    // Neither copy of lv1call.h lists 5.
    rt.hypervisor.dispatch(&HypercallRequest {
        unit: caller,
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

    rt.serve_spu_thread_interrupt_mailbox(spu);

    let queued = rt
        .lv2_host()
        .event_queues()
        .lookup(queue)
        .expect("the queue")
        .len();
    assert_eq!(queued, 0, "no event");
    assert_eq!(
        rt.registry.get(spu).and_then(|unit| unit.out_mailboxes()),
        Some(OutMailboxes {
            out_mbox: Some(DATA3),
            out_intr_mbox: Some(word),
        }),
        "neither mailbox read"
    );
    assert!(
        rt.registry
            .get_mut(spu)
            .is_some_and(|unit| unit.take_out_intr_mbox_interrupt()),
        "the interrupt stays pending"
    );
}
