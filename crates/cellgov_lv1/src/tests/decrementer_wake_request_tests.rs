//! The decrementer wake of a thread while a type 1 SPE runs a request and
//! nothing but decrementers is left.

use super::*;
use crate::group::spe::{SpeChange, SpeRequest};

#[test]
fn a_wait_for_a_request_is_refused_only_when_no_paused_thread_takes_an_interrupt() {
    // The raise left the bit in thread 1's shadow while its mask was 0, and a
    // store then set the mask. The return of thread 1's own decrementer wake
    // delivers the interrupt [OFW-4.93 lv1 a:0x0FC4-0x101C], so CellGov
    // refuses the wake of neither thread. A thread 1 in a pause that its
    // decrementer does not end makes no such return, so CellGov refuses the
    // wake of thread 0 despite that bit.
    let resume = |thread, external| {
        Ok(Some(ThreadResume {
            thread,
            external,
            clears_decrementer: true,
        }))
    };
    let refused = Err(HypercallRefusal::UnmodelledInput {
        number: PAUSE,
        unit: UNIT,
        pc: IDLE_SC,
        what: unmodelled(UNANSWERED_REQUEST),
    });
    let mut groups = raised_while_paused();
    groups.apply(
        InterruptChange::ThreadPaused(PausedThread {
            thread: 0,
            decrementer_wakes: true,
            decrementer_expiry: None,
        })
        .into(),
    );
    groups.apply(SpeChange::RequestStarted(SpeRequest { spe: 11, block: 0 }).into());
    let msrs = SavedMsrs([None, Some(KERNEL_MSR)]);
    // Each row: the thread that wakes, thread 1's mask, whether thread 1's
    // decrementer ends its pause, whether nothing but decrementers is left,
    // and the answer.
    let rows = [
        (0, 0, true, false, resume(0, None)),
        (0, 0, true, true, refused),
        (0, PLUG_BIT, true, true, resume(0, None)),
        (0, PLUG_BIT, false, true, refused),
        (1, 0, true, true, refused),
        (1, PLUG_BIT, true, true, resume(1, Some(DELIVERY))),
    ];
    for (thread, mask, decrementer_wakes, nothing_else_left, expected) in rows {
        let mut groups = groups.clone();
        groups.apply(
            InterruptChange::ThreadPaused(PausedThread {
                thread: 1,
                decrementer_wakes,
                decrementer_expiry: None,
            })
            .into(),
        );
        let last = DecrementerWake {
            nothing_else_left,
            ..wake(thread)
        };
        let answer = wake_entry(&last, Some("4.93"), &groups, &storage(mask), &msrs);
        assert_eq!(
            answer, expected,
            "thread {thread}, mask {mask:#x}, thread 1 wakes {decrementer_wakes}, \
             nothing else {nothing_else_left}"
        );
    }
}
