//! A disk completion's event interrupts a running thread of the device's port.

use super::*;

#[test]
fn a_completion_interrupts_the_running_thread_of_the_devices_port() {
    let mut rt = runtime_with_request(1_000);
    rt.set_sector_source(DEVICE, 2, Arc::new(SectorBytes(vec![0xA5; 512])));
    // The thread waits for a pause that no other thread makes, so it runs.
    let never = Shared::default();
    let seen = register(&mut rt, 1, vec![Step::AwaitPause], Some(never));
    rt.time = GuestTicks::new(1_000);
    rt.registry.set_clock(UnitId::new(0), rt.time);
    rt.fire_storage_completion();
    assert_eq!(only_request(&rt).completion, Some(0));
    assert_eq!(seen.borrow().raisers, [ExternalRaiser::Handler]);
}
