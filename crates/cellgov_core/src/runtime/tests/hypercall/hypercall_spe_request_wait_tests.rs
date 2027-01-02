//! The run stops at a decrementer wake when every thread waits for the end
//! of an SPE's request, and goes on while something else can wake one.

use cellgov_dma::{DmaCompletion, DmaDirection, DmaRequest};
use cellgov_exec::{ChannelStall, StallWake};
use cellgov_lv1::{GpuChange, GpuFlips, SpeChange, SpeRequest};
use cellgov_ps3_abi::hw::spu::SPU_RD_EVENT_STAT;
use cellgov_time::GuestTicks;

use super::*;
use crate::timer_queue::TimerWakeKind;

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
    /// Another thread in a `pause` in mode 0, whose decrementer reaches 0
    /// at the same deadline. It pauses first, so its wake fires first.
    OtherDecrementer,
    /// Another thread in a `pause` in mode 0, whose decrementer reaches 0
    /// after the deadline, so its wake stays queued.
    LaterDecrementer,
    /// The event wake of an [`EventWaiter`], which is due at the deadline
    /// and fires after the decrementer wake.
    EventWake,
    /// The event wake of an [`EventWaiter`], which is due after the
    /// deadline.
    LaterWake,
    /// A transfer that lands at the deadline on the line that an
    /// [`EventWaiter`] reserved.
    Landing,
}

/// The line that an [`EventWaiter`] reserves.
const LINE: u64 = 0x1000;

/// Reserves [`LINE`] in its first step and waits for an event, as an SPU
/// does, then finishes.
#[derive(Clone)]
struct EventWaiter {
    id: UnitId,
    steps: u32,
}

impl ExecutionUnit for EventWaiter {
    type Snapshot = u32;
    fn unit_id(&self) -> UnitId {
        self.id
    }
    fn status(&self) -> UnitStatus {
        if self.steps >= 2 {
            UnitStatus::Finished
        } else {
            UnitStatus::Runnable
        }
    }
    fn channel_stall(&self) -> Option<ChannelStall> {
        (self.steps == 1).then_some(ChannelStall {
            channel: SPU_RD_EVENT_STAT,
            wake: StallWake::Event,
        })
    }
    fn local_reservation(&self) -> Option<u64> {
        (self.steps == 1).then_some(LINE)
    }
    fn run_until_yield(
        &mut self,
        _budget: Budget,
        _ctx: &ExecutionContext<'_>,
        effects: &mut Vec<Effect>,
    ) -> ExecutionStepResult {
        self.steps += 1;
        let reason = if self.steps == 1 {
            effects.push(Effect::ReservationAcquire {
                line_addr: LINE,
                source: self.id,
            });
            YieldReason::ChannelStall
        } else {
            YieldReason::Finished
        };
        result(reason, LocalDiagnostics::empty(), None)
    }
    fn snapshot(&self) -> u32 {
        self.steps
    }
}

/// Registers an [`EventWaiter`] and steps `rt` until the thread of `seen`
/// is in its `pause` and the waiter waits.
fn wait_beside_the_pause(rt: &mut Runtime, seen: &Shared) -> UnitId {
    let waiter = rt.register_unit_with(|id| EventWaiter { id, steps: 0 });
    for _ in 0..STEP_CAP {
        if seen.borrow().paused {
            break;
        }
        let mut step = rt.step().expect("a step before the pause");
        rt.commit_step(&mut step).expect("commit");
    }
    assert!(seen.borrow().paused);
    assert_eq!(rt.registry().lowest_runnable_clock(), None);
    waiter
}

/// A put of `len` bytes onto [`LINE`] from a unit that the run does not
/// hold.
fn put_on_line(len: u64) -> DmaRequest {
    let range = |start| ByteRange::new(GuestAddr::new(start), len).expect("a range");
    DmaRequest::new(DmaDirection::Put, range(0), range(LINE), UnitId::new(99))
        .expect("equal lengths")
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
        (Left::OtherDecrementer, true, true),
        (Left::LaterDecrementer, true, true),
        (Left::EventWake, true, false),
        (Left::LaterWake, true, false),
        (Left::Landing, true, false),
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
        script.extend([call(SEND_SC, PAUSE, &[0]), Step::Idle(10)]);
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
            Left::OtherDecrementer | Left::LaterDecrementer => {
                let script = vec![call(SEND_SC, PAUSE, &[0])];
                let other = register(&mut rt, 0, script, None);
                let deadline = if matches!(left, Left::LaterDecrementer) {
                    later.raw()
                } else {
                    DEADLINE
                };
                other.borrow_mut().decrementer_deadlines = vec![deadline];
            }
            Left::EventWake | Left::LaterWake => {
                let waiter = wait_beside_the_pause(&mut rt, &seen);
                let deadline = if matches!(left, Left::LaterWake) {
                    later
                } else {
                    GuestTicks::new(DEADLINE)
                };
                let displaced = rt
                    .timer_wakes
                    .insert(deadline, waiter, TimerWakeKind::UnitEvent);
                assert_eq!(displaced, None, "{row}");
            }
            Left::Landing => {
                wait_beside_the_pause(&mut rt, &seen);
                let bytes = vec![0xA5; 4];
                let landing =
                    DmaCompletion::new(put_on_line(bytes.len() as u64), GuestTicks::new(DEADLINE));
                rt.dma_queue.enqueue(landing, Some(bytes));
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
                what.thing,
                "the end of the request that `authenticate_program_segment` started on a type 1 \
                 SPE, which waits for a block while each thread waits",
                "{row}"
            );
        } else {
            assert_eq!(end, StepError::NoRunnableUnit, "{row}");
            assert_eq!(writes, [(0, DEADLINE)], "{row}");
            assert_eq!(rt.hypervisor().refusal(), None, "{row}");
        }
    }
}
