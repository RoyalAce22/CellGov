//! Fires lv1's display event and the ends of its flip timers at their guest
//! times.
//!
//! The hypervisor holds these times as part of its GPU state, so a snapshot
//! and the state hash cover the clock. Guest time alone decides when the
//! events fire.

use cellgov_effects::Effect;
use cellgov_event::UnitId;
use cellgov_lv1::DisplayEvent;
use cellgov_time::GuestTicks;
use cellgov_trace::HostWriter;

use crate::runtime::hypercall::{running_threads, saved_msrs};
use crate::runtime::spaces::{resolve_space_memory, AddressSpaceId};
use crate::runtime::Runtime;

impl Runtime {
    /// The tick of the next display event, or `None` in the cases that
    /// [`cellgov_lv1::GpuState::next_display_event`] lists.
    pub(super) fn next_display_event(&self) -> Option<GuestTicks> {
        self.hypervisor.groups().gpu().next_display_event()
    }

    /// The tick at which the next flip timer of a display head ends, if one
    /// runs.
    pub(super) fn next_flip_timer(&self) -> Option<GuestTicks> {
        self.hypervisor.groups().gpu().flips().next_timer()
    }

    /// Whether a display event or the end of a flip timer is due at the
    /// runtime's time.
    pub(super) fn display_event_is_due(&self) -> bool {
        let events = [self.next_display_event(), self.next_flip_timer()];
        events.into_iter().flatten().any(|tick| tick <= self.time)
    }

    /// Fires the display event or the end of a flip timer that is due at the
    /// runtime's time, if any.
    ///
    /// The call wakes or interrupts the threads that lv1's handler reaches.
    /// When both are due, it fires the end of the timer, and the display
    /// event stays due.
    ///
    /// The runtime fires nothing while it holds a run-stopping refusal. A
    /// refusal of the event leaves the event due, and the run stops with that
    /// refusal.
    pub(super) fn fire_display_event(&mut self) {
        let due = self.display_event_is_due();
        if !due || self.landed_refusal().is_some() {
            return;
        }
        let event = DisplayEvent {
            // The event has no unit behind it. Its writes name the unit that
            // ran last.
            unit: self.last_scheduled_unit.unwrap_or(UnitId::new(0)),
            tick: self.time,
            time_base: self.time_base,
        };
        let msrs = saved_msrs(&self.registry);
        let paused = self.hypervisor.groups().interrupt().paused();
        let running = running_threads(&self.registry, paused, self.time, self.time_base);
        let memory = resolve_space_memory(&self.memory, &self.spaces, AddressSpaceId::BOOT);
        let Ok(answer) = self
            .hypervisor
            .raise_display_event(&event, memory, &msrs, &running)
        else {
            return;
        };
        for effect in &answer.effects {
            self.land_display_write(effect);
        }
        for resume in &answer.resumed {
            self.resume_paused_thread(resume);
        }
        for interrupt in &answer.interrupted {
            self.interrupt_running_thread(interrupt);
        }
    }

    /// Lands one write of the event. No unit made the write, so each unit
    /// that holds a reservation on its granule loses it.
    ///
    /// # Panics
    ///
    /// Panics in a debug build in these cases:
    /// - `effect` is not an [`Effect::SharedWriteIntent`];
    /// - the memory refuses the write.
    fn land_display_write(&mut self, effect: &Effect) {
        let Effect::SharedWriteIntent { range, bytes, .. } = effect else {
            debug_assert!(false, "a display event carries {effect:?}");
            return;
        };
        let landed = self.host_write(
            HostWriter::Hypervisor,
            AddressSpaceId::BOOT,
            *range,
            bytes.bytes(),
            None,
        );
        if let Err(err) = landed {
            debug_assert!(false, "a display event write failed: {err}");
            self.lv2_host.log_invariant_break(
                "display_clock.write_failed",
                format_args!(
                    "a display event write at {:#x} failed: {err}",
                    range.start().raw()
                ),
            );
        }
    }
}
