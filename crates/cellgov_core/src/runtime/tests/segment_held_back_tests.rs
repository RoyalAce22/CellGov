//! An SPE call that comes at or after the time of a segment request's step,
//! with the clock of another thread before the step, at it, or at the call.

use cellgov_ps3_abi::hw::spu_privilege_1::INT_STAT_OFFSETS;
use cellgov_ps3_abi::lv1::call::{
    DESTRUCT_LOGICAL_SPE, GET_SPE_INTERRUPT_STATUS, SET_SPE_INTERRUPT_MASK,
    SET_SPE_TRANSITION_NOTIFIER,
};
use cellgov_ps3_abi::lv2::spu::raw_spu::INT_STAT_MAILBOX;

use super::*;

/// The number of the thread that is behind. It has no plug.
const BEHIND: u8 = 2;

/// A port on no plug.
const OTHER_PORT: u64 = OUTLET + 1;

/// A service that refuses each request, so the program ends at its first step.
#[derive(Debug)]
struct Refuses;

impl SegmentService for Refuses {
    fn identity(&self) -> [u8; 32] {
        [2; 32]
    }
    fn start(&self, _: &SegmentRequest) -> Result<SegmentStart, SegmentRefusal> {
        Err(SegmentRefusal::NoKey)
    }
    fn plain_bytes(&self, _: &SegmentRequest, _: &[u8]) -> Result<Vec<u8>, SegmentRefusal> {
        Err(SegmentRefusal::NoKey)
    }
}

/// The port of the SPE's notifier.
fn notified(rt: &Runtime) -> Option<u64> {
    let notifiers = rt.hypervisor().groups().spe().notifiers().notifiers();
    notifiers.get(&SPE).map(|notifier| notifier.port)
}

#[test]
fn an_spe_call_from_the_tick_of_a_segment_step_on_runs_after_the_step() {
    // Thread 1 waits in a `pause`. The first step of an accepted request writes
    // the value 6 to the mailbox. lv1 keeps the mailbox bit in its status and
    // gives the event under the mask of the request. The first step of a
    // refused request ends the program, and lv1 gives the event on the port of
    // the notifier.
    // Facts: `lv1.spe.type_1_interrupts.event`,
    // `lv1.spe.type_1_interrupts.kept_status`,
    // `topic:lv1.spe.type_1_request_end`.
    //
    // Each row: whether the service accepts the request, the call with its
    // inputs, the r4 of the answer, and the notifier's port after the call.
    let rows = [
        (
            true,
            GET_SPE_INTERRUPT_STATUS,
            [SPE, 2, 0],
            INT_STAT_MAILBOX,
            Some(PORT),
        ),
        (true, CLEAR_SPE_INTERRUPT_STATUS, [SPE, 2, 0], 0, Some(PORT)),
        (
            true,
            LOGICAL_SPU_GET_MFC_CONTROL,
            [SPE, 0x4000, 0],
            6,
            Some(PORT),
        ),
        // The call is a refusal while the SPE runs the request.
        (false, SET_SPE_INTERRUPT_MASK, [SPE, 2, 0], 0, Some(PORT)),
        (
            false,
            SET_SPE_TRANSITION_NOTIFIER,
            [SPE, 1, OTHER_PORT],
            0,
            Some(OTHER_PORT),
        ),
        (false, SET_SPE_TRANSITION_NOTIFIER, [SPE, 0, 0], 0, None),
        (false, DESTRUCT_LOGICAL_SPE, [SPE, 0, 0], 0, None),
    ];
    for (accepts, number, inputs, r4, port) in rows {
        let service: Arc<dyn SegmentService> = if accepts {
            Arc::new(Inverts)
        } else {
            Arc::new(Refuses)
        };
        // The ticks that the other thread runs before the call, and the ticks
        // that the call costs, both from the tick of the step.
        for (ran, cost) in [(-1, 5), (0, 5), (5, 5), (-1, 0), (0, 0)] {
            let row = format!("call {number} {inputs:?}, ran {ran}, cost {cost}");
            let mut rt = request_runtime(Some(Arc::clone(&service)));
            let other = InterruptChange::PortConstructed(EventReceivePort::new(OTHER_PORT));
            rt.hypervisor.apply_change_unchecked(other.into());
            let script = vec![start(), call(SEND_SC, PAUSE, &[1]), Step::Idle(50)];
            let paused = register(&mut rt, 1, script, None);
            // The decrementer stays positive.
            paused.borrow_mut().decrementer = u32::MAX >> 1;
            step(&mut rt);
            step(&mut rt);
            let due = rt.next_segment_event().expect("the step of the request");
            let event = due.raw() - rt.time().raw();
            let shadow = (rt.hypervisor().groups().spe().spes().spe(SPE))
                .expect("the SPE")
                .shadow_real;
            // The other thread continues after the call.
            let ran = event.checked_add_signed(ran).expect("a number of ticks");
            let script = vec![Step::Idle(ran), Step::AwaitPause];
            register(&mut rt, BEHIND, script, Some(Shared::default()));
            let mut args = [number, 0, 0, 0, 0, 0, 0, 0, 0];
            args[1..4].copy_from_slice(&inputs);
            let script = vec![Step::CallCosting(event + cost, SEND_SC, args)];
            let (caller, _) = spawn(&mut rt, 0, script, None, KERNEL_MSR, 0);
            for _ in 0..STEP_CAP {
                let refused = rt.hypervisor().refusal().is_some();
                if refused || rt.registry.has_syscall_return(caller) {
                    break;
                }
                step(&mut rt);
            }

            assert_eq!(rt.hypervisor().refusal(), None, "{row}");
            let status = rt.registry_mut().drain_syscall_return(caller);
            assert_eq!(status, Some(0), "{row}");
            let outputs = rt.registry_mut().drain_register_writes(caller);
            assert_eq!(outputs.first(), Some(&(4, r4)), "{row}");
            assert_eq!(rt.next_segment_event(), None, "{row}");
            let woken = rt.hypervisor().groups().interrupt().paused().thread(1);
            assert_eq!(woken, None, "{row}");
            assert_eq!(notified(&rt), port, "{row}");
            // lv1's copy of the kept status.
            let copy = read(&rt, shadow + INT_STAT_OFFSETS[2], 8);
            let kept = if accepts { INT_STAT_MAILBOX } else { 0 };
            assert_eq!(copy, kept.to_be_bytes(), "{row}");
        }
    }
}
