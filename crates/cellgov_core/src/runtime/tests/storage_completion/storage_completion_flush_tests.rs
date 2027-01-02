//! The runtime completes a flush, which has no sectors to land.

use super::*;

#[test]
fn a_flush_completes_with_no_sector_source_and_wakes_the_paused_thread() {
    let mut rt = runtime_with_request(1_000);
    let flush = StorageRequest {
        kind: StorageRequestKind::Flush,
        region: 0,
        count: 0,
        flags: 0,
        buffer: 0,
        ..request(1_000)
    };
    let requested: StateChange = StorageChange::DeviceRequested(flush).into();
    rt.hypervisor.apply_change_unchecked(requested);
    let seen = register(&mut rt, 1, vec![call(SEND_SC, PAUSE, &[1])], None);
    let mut step = rt.step().expect("the pause");
    rt.commit_step(&mut step).expect("commit");
    rt.time = GuestTicks::new(1_000);
    rt.fire_storage_completion();
    assert_eq!(rt.hypervisor().refusal(), None);
    assert_eq!(only_request(&rt).completion, Some(0));
    // The event's status doubleword is the only write.
    let writes: Vec<_> = (rt.observations().host_writes.iter())
        .map(|write| write.range.start().raw())
        .collect();
    assert_eq!(writes, [BITMAP]);
    let woken = rt.step().expect("the step after the wake");
    assert_eq!(woken.unit, step.unit);
    assert_eq!(seen.borrow().interrupts, 1);
}
