//! A disk completion's write clears a reservation, and the unit that waits
//! on it resumes at the completion's tick.

use cellgov_exec::{ChannelStall, StallWake};
use cellgov_ps3_abi::hw::spu::SPU_RD_EVENT_STAT;

use super::*;

/// A unit that is parked on an event while it holds a reservation.
#[derive(Clone)]
struct Waiter(UnitId);

impl ExecutionUnit for Waiter {
    type Snapshot = ();
    fn unit_id(&self) -> UnitId {
        self.0
    }
    fn status(&self) -> UnitStatus {
        UnitStatus::Blocked
    }
    fn channel_stall(&self) -> Option<ChannelStall> {
        Some(ChannelStall {
            channel: SPU_RD_EVENT_STAT,
            wake: StallWake::Event,
        })
    }
    fn local_reservation(&self) -> Option<u64> {
        Some(BUFFER)
    }
    fn run_until_yield(
        &mut self,
        _budget: Budget,
        _ctx: &ExecutionContext<'_>,
        _effects: &mut Vec<Effect>,
    ) -> ExecutionStepResult {
        unreachable!("no step selects a parked unit")
    }
    fn snapshot(&self) {}
}

#[test]
fn a_waiter_whose_reservation_the_disk_write_clears_resumes_in_the_same_firing_pass() {
    let mut rt = runtime_with_request(1_000);
    rt.set_sector_source(DEVICE, 2, Arc::new(SectorBytes(vec![0xA5; 512])));
    // The completion's event goes to the paused thread 1.
    register(&mut rt, 1, vec![call(SEND_SC, PAUSE, &[1])], None);
    let waiter = rt.registry_mut().register_with(Waiter);
    rt.reservations_mut()
        .insert_or_replace(waiter, ReservedLine::containing(BUFFER));
    let mut step = rt.step().expect("the pause");
    rt.commit_step(&mut step).expect("commit");
    assert!(rt.reservations().is_held_by(waiter));
    let _ = rt.fire_due_events(GuestTicks::new(1_000));
    assert_eq!(only_request(&rt).completion, Some(0));
    assert_eq!(
        rt.registry().effective_status(waiter),
        Some(UnitStatus::Runnable)
    );
    assert_eq!(rt.registry().clock(waiter), GuestTicks::new(1_000));
}
