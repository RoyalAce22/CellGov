//! A commit parks its source before it fires the events that come before the
//! sample of the device lines.

use cellgov_dma::{DmaCompletion, DmaDirection, DmaRequest};
use cellgov_time::GuestTicks;

use super::*;

#[test]
fn a_transfer_that_lands_inside_the_waiting_step_ends_the_wait_of_its_issuer() {
    // The completion of the transfer comes at tick 10, inside the step that
    // ends at tick 20 with a wait for it.
    let mut rt = runtime_with(&[(DEVICE, LOW)]);
    rt.route_register_line(DEVICE, INTERRUPT);
    let (unit, _) = spawn(&mut rt, 1, vec![Step::Idle(20)], None, KERNEL_MSR, 0);
    let mut step = rt.step().expect("the step");
    step.result.yield_reason = YieldReason::DmaWait;
    let range = |at| ByteRange::new(GuestAddr::new(at), 8).expect("a doubleword");
    let put = DmaRequest::new(DmaDirection::Put, range(0x100), range(0x200), unit)
        .expect("equal-length ends");
    let landing = DmaCompletion::new(put, GuestTicks::new(10));
    rt.dma_queue.enqueue(landing, None);

    let outcome = rt.commit_step(&mut step).expect("commit");

    assert_eq!(outcome.dma_completions_fired, 1);
    let status = rt.registry.effective_status(unit);
    assert_eq!(status, Some(UnitStatus::Runnable));
}
