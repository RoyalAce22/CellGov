//! Decrementer wakes go on while an SPE waits for a block, up to the SPE's
//! run time limit.

use cellgov_lv1::RunTimeout;
use cellgov_time::TICKS_PER_TB_TICK;

use super::*;

/// The ticks of the decrementer wakes that the second and the third `pause`
/// wait for. The SPE waits for a block before the first of these wakes.
const WAKES: [u64; 2] = [usec_to_ticks(1_000), usec_to_ticks(2_000)];

/// The reason of the stop while each thread waits, with no run time limit.
const UNANSWERED: &str = "the end of the request that `authenticate_program_segment` started on a \
                          type 1 SPE, which waits for a block while each thread waits";

/// The reason of the stop at the run time limit.
const OVER_LIMIT: &str =
    "a program segment request that passes the run time limit of its SPE, where lv1 ends it";

/// What the run ends with.
enum End {
    /// The kernel queues the block after the last wake.
    Block,
    /// A refusal of this hypercall, for this reason, at this number of
    /// decrementer wakes.
    Refused(u64, &'static str, usize),
}

#[test]
fn decrementer_wakes_go_on_up_to_the_run_time_limit_of_the_spe_that_waits() {
    // lv1 arms no timer for the limit 0. For a limit that is not 0, it ends
    // the request at the limit. Facts: `lv1.spe.run_timeout_of_a_type_1_spe.15`.
    let between = (WAKES[0] + WAKES[1]) / 2;
    let rows = [
        (0, End::Refused(PAUSE, UNANSWERED, 0)),
        (
            between,
            End::Refused(AUTHENTICATE_PROGRAM_SEGMENT, OVER_LIMIT, 1),
        ),
        (100 * WAKES[1], End::Block),
    ];
    for (limit, end) in rows {
        let mut rt = request_runtime(Some(Arc::new(Inverts)));
        let timeout = RunTimeout {
            spe: SPE,
            limit: limit / TICKS_PER_TB_TICK,
        };
        rt.hypervisor
            .apply_change_unchecked(SpeChange::RunTimeoutSet(timeout).into());
        let pause = |mode| call(SEND_SC, PAUSE, &[mode]);
        let mut script = vec![start(), pause(1)];
        script.extend(handler());
        script.extend([pause(0), pause(0)]);
        script.extend(queue(0, false));
        script.push(pause(1));
        let seen = register(&mut rt, 1, script, None);
        // DEC is not negative at the return of the first pause, which is in
        // mode 1 and reads no deadline.
        seen.borrow_mut().decrementer = u32::MAX >> 1;
        seen.borrow_mut().decrementer_deadlines = vec![0, WAKES[0], WAKES[1]];

        let error = run_to_error(&mut rt);

        let refusal = rt.hypervisor().refusal();
        let writes = seen.borrow().decrementer_writes.clone();
        let wakes = WAKES.map(|tick| writes.contains(&(0, tick)));
        let wakes = wakes.into_iter().filter(|&woke| woke).count();
        match end {
            End::Block => {
                assert_eq!((error, refusal), (StepError::NoRunnableUnit, None));
                assert_eq!(wakes, WAKES.len());
                assert_eq!(read(&rt, COMMANDS + 20, 4), 0x1002u32.to_be_bytes());
            }
            End::Refused(expected, reason, expected_wakes) => {
                assert_eq!(error, StepError::HypercallRefused, "limit {limit}");
                let Some(HypercallRefusal::UnmodelledInput { number, what, .. }) = refusal else {
                    panic!("limit {limit}: {refusal:?}");
                };
                assert_eq!(
                    (number, what.thing, wakes),
                    (expected, reason, expected_wakes),
                    "limit {limit}"
                );
            }
        }
    }
}
