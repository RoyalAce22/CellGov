//! The run stops at a decrementer wake when every thread waits for the end
//! of an SPE's request, and goes on while something else can wake one.

use cellgov_lv1::{GpuChange, GpuFlips, SpeChange, SpeRequest};
use cellgov_time::GuestTicks;

use super::*;

/// What else can wake a thread at the decrementer deadline.
#[derive(Debug, Clone, Copy)]
enum Left {
    Nothing,
    /// The display clock, which has no last event.
    DisplayEvent,
    /// A flip timer that ends after the deadline.
    FlipTimer,
    /// Another thread, which runs across the deadline.
    OtherThread,
}

fn gpu(rt: &mut Runtime, change: GpuChange) {
    rt.hypervisor.apply_change_unchecked(change.into());
}

#[test]
fn a_wait_for_a_request_stops_the_run_only_when_nothing_but_the_decrementer_is_left() {
    const DEADLINE: u64 = 8;
    // The kernel's idle thread pauses in mode 0 in a loop
    // [OFW-4.93 lv2_kernel a:0x800000000026517C-0x8000000000265188], so its
    // decrementer never lets the run block.
    let rows = [
        (Left::Nothing, true, true),
        (Left::DisplayEvent, true, true),
        (Left::FlipTimer, true, false),
        (Left::OtherThread, true, false),
        (Left::Nothing, false, false),
    ];
    for (left, requested, stops) in rows {
        let row = format!("{left:?}, request {requested}");
        let mut rt = runtime(0);
        if requested {
            let request = SpeRequest { spe: 11, block: 0 };
            rt.hypervisor
                .apply_change_unchecked(SpeChange::RequestStarted(request).into());
        }
        let mut script = setup();
        script.push(call(SEND_SC, PAUSE, &[0]));
        let seen = register(&mut rt, 1, script, None);
        seen.borrow_mut().decrementer_deadlines = vec![DEADLINE];
        let later = GuestTicks::new(1_000);
        match left {
            Left::Nothing => {}
            Left::DisplayEvent => gpu(&mut rt, GpuChange::DisplayEventDue(Some(later))),
            Left::FlipTimer => {
                let mut flips = GpuFlips::default();
                flips.heads[1].timer = Some(later);
                gpu(&mut rt, GpuChange::FlipsSet(flips));
            }
            Left::OtherThread => {
                let mut send = [0; 9];
                send[0] = SEND_EVENT_LOCALLY;
                send[1] = PORT;
                let script = vec![Step::AwaitPause, Step::CallCosting(10, SEND_SC, send)];
                register(&mut rt, 0, script, Some(Rc::clone(&seen)));
            }
        }
        let end = run_to_error(&mut rt);
        let writes = seen.borrow().decrementer_writes.clone();
        if stops {
            assert_eq!(end, StepError::HypercallRefused, "{row}");
            assert_eq!(writes, [], "{row}");
            let refusal = rt.hypervisor().refusal();
            let Some(HypercallRefusal::UnmodelledInput { number, what, .. }) = refusal else {
                panic!("{row}: {refusal:?}");
            };
            assert_eq!(number, PAUSE, "{row}");
            assert_eq!(
                what,
                "the end of the request that `authenticate_program_segment` started on a type 1 \
                 SPE, for which each thread waits",
                "{row}"
            );
        } else {
            assert_eq!(end, StepError::NoRunnableUnit, "{row}");
            assert_eq!(writes, [(0, DEADLINE)], "{row}");
            assert_eq!(rt.hypervisor().refusal(), None, "{row}");
        }
    }
}
