//! Ends the actions of devices at their guest times.
//!
//! The words of a device's register file hold the tick at which each action
//! ends ([`cellgov_mem::RegisterTimer`]), so a snapshot and the state hash
//! cover the tick. The end of an action can change the request line of a
//! device. The runtime gives such a line to the hypervisor at the tick of the
//! end. lv1 then reads each interrupt mask as it was at that tick; see
//! [`super::mask_stores`].

use cellgov_event::UnitId;
use cellgov_mem::RegisterTick;
use cellgov_time::GuestTicks;

use crate::runtime::Runtime;

impl Runtime {
    /// The tick at which the next action of a device ends, or `None` while no
    /// action runs.
    pub(super) fn next_device_action(&self) -> Option<GuestTicks> {
        let next = self.memory.next_register_action()?;
        Some(GuestTicks::new(next.0))
    }

    /// Whether an action of a device is due at the runtime's time.
    pub(super) fn device_action_is_due(&self) -> bool {
        self.next_device_action()
            .is_some_and(|tick| tick <= self.time)
    }

    /// Ends each action of a device that is due at `tick`, and returns whether
    /// it ended one.
    ///
    /// The call ends nothing while the clock of a runnable unit is before
    /// `tick`, because that unit can still store to the device. When the call
    /// ends an action, it leaves the runtime's time at `tick`. Before the call,
    /// the caller checks that the runtime holds no run-stopping refusal.
    pub(super) fn end_device_actions(&mut self, tick: GuestTicks) -> bool {
        let due = self.next_device_action().is_some_and(|at| at <= tick);
        let lowest = self.registry.lowest_runnable_clock();
        if !due || lowest.is_some_and(|lowest| tick > lowest) {
            return false;
        }
        self.time = tick;
        self.reach_masks(tick);
        let before = self.hypervisor.device_lines().sample(&self.memory);
        self.memory.end_register_actions(RegisterTick(tick.raw()));
        let after = self.hypervisor.device_lines().sample(&self.memory);
        // No unit is behind the event. Its writes name the unit that ran last.
        let source = self.last_scheduled_unit.unwrap_or(UnitId::new(0));
        for (interrupt, line) in after {
            // A line that a store of the present commit raised goes to the
            // hypervisor with that commit.
            if before.contains(&(interrupt, line)) {
                continue;
            }
            if !self.raise_device_line(source, interrupt, line) {
                break;
            }
        }
        self.drain_invariant_breaks_to_trace();
        self.wake_reservation_lost_waiters();
        self.registry.sync_clocks(tick);
        true
    }
}
