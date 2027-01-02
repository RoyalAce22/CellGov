//! The events due by a commit's tick come before the commit's access to the
//! area of an SPU: a store, or a load that takes a message.

use cellgov_dma::{DmaCompletion, DmaDirection, DmaRequest};
use cellgov_ps3_abi::hw::spu_area::{
    SPU_CHNL_INDEX_OFFSET, SPU_CHNL_INDEX_RESET, SPU_OUT_INTR_MBOX_OFFSET,
};
use cellgov_ps3_abi::lv1::spe::LOGICAL_SPE_PRIV2_OFFSET;

use super::super::super::super::spu_channels::OutboundMailbox;
use super::super::super::super::spu_privilege_1::tests::{
    open_spu_that_wrote, open_stopped_spu, AT, SPU,
};
use super::*;
use crate::timer_queue::TimerWakeKind;

/// The tick of each event. The step starts before it and ends after it.
const DUE: u64 = 20;

/// The message in the outbound interrupt mailbox of the SPU.
const MESSAGE: u32 = 5;

#[test]
fn the_events_of_a_step_come_before_its_access_to_the_area_of_an_spu() {
    // Each row gives the step, the thread whose plug the display event raises,
    // whether the next step gets registers, and whether the access is a load.
    // Only the return of a call gives registers. Thread 0 registered no
    // bitmap, so lv1's raise on its plug is refused.
    let construct = [CONSTRUCT_EVENT_RECEIVE_PORT, 0, 0, 0, 0, 0, 0, 0, 0];
    let call = Step::CallCosting(50, RECORD_SC, construct);
    let rows = [
        ("a call", call, 1, true, false),
        ("a load", Step::Idle(50), 1, false, true),
        ("a load, a refused event", Step::Idle(50), 0, false, true),
        ("a refused event", Step::Idle(50), 0, false, false),
        ("no call", Step::Idle(50), 1, false, false),
    ];
    // A store that reaches no area brings no event forward.
    let mut rt = runtime_with_context(PLUG_BIT);
    open_stopped_spu(&mut rt);
    let outside = ByteRange::new(GuestAddr::new(0x100), 8).expect("a doubleword");
    let store = Effect::shared_write(
        outside,
        WritePayload::from_slice(&[0; 8]),
        cellgov_event::UnitId::new(0),
        GuestTicks::ZERO,
    );
    let boot = crate::runtime::spaces::AddressSpaceId::BOOT;
    assert!(!rt.stores_to_spu_area(boot, &[store]));
    for (name, step, plug_of, returns, loads) in rows {
        let mut rt = runtime_with_context(PLUG_BIT);
        open_spu_that_wrote(&mut rt, Some(MESSAGE));
        rt.hypervisor
            .apply_change_unchecked(outlet_on(plug_of).into());
        let (thread, seen) = spawn(&mut rt, 1, vec![step], None, KERNEL_MSR, 0);
        // The step leaves a decrementer that did not end.
        seen.borrow_mut().decrementer = 1_000;
        let mut step = rt.step().expect("the storing step");
        assert_eq!(step.unit, thread);

        set_due(&mut rt, DUE);
        let due = GuestTicks::new(DUE);
        rt.timer_wakes
            .insert(due, thread, TimerWakeKind::Decrementer);
        let range = |at| ByteRange::new(GuestAddr::new(at), 8).expect("a doubleword");
        let put = DmaRequest::new(DmaDirection::Put, range(0x100), range(0x200), thread)
            .expect("equal-length ends");
        rt.dma_queue.enqueue(DmaCompletion::new(put, due), None);
        let register = |offset| range(AT.area + LOGICAL_SPE_PRIV2_OFFSET + offset);
        step.effects.push(if loads {
            Effect::SharedReadIntent {
                range: register(SPU_OUT_INTR_MBOX_OFFSET),
                source: thread,
            }
        } else {
            Effect::shared_write(
                register(SPU_CHNL_INDEX_OFFSET),
                WritePayload::from_slice(&7_u64.to_be_bytes()),
                thread,
                GuestTicks::ZERO,
            )
        });
        let outcome = rt.commit_step(&mut step).expect("commit");

        assert_eq!(outcome.dma_completions_fired, 1, "{name}");
        let area = &rt.spu_areas.0[&SPU];
        let message = rt.spu_outbound_message(area.unit, OutboundMailbox::Interrupt);
        let seen_by_spu = (area.channels.index, message);
        if plug_of == 0 {
            let refusal = Some(StepError::HypercallRefused);
            assert_eq!(rt.landed_refusal(), refusal, "{name}");
            let untouched = (SPU_CHNL_INDEX_RESET, Some(MESSAGE));
            assert_eq!(seen_by_spu, untouched, "{name}");
            continue;
        }
        let accessed = if loads {
            (SPU_CHNL_INDEX_RESET, None)
        } else {
            (7, Some(MESSAGE))
        };
        assert_eq!(seen_by_spu, accessed, "{name}");
        // The thread takes the interrupt at its next step. The events write
        // no register that the committed step left.
        rt.step().expect("the interrupt");
        let seen = seen.borrow();
        assert_eq!(seen.interrupts, 1, "{name}");
        assert_eq!(!seen.writes[1].is_empty(), returns, "{name}");
        assert_eq!(seen.decrementer_writes, [], "{name}");
    }
}
