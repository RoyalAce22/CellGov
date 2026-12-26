//! Fires lv1's display event at its guest time.
//!
//! The hypervisor holds the time of the next event as part of its GPU
//! state, so a snapshot and the state hash cover the clock. The event is a
//! function of guest time only.

use cellgov_effects::Effect;
use cellgov_event::UnitId;
use cellgov_lv1::DisplayEvent;
use cellgov_time::GuestTicks;
use cellgov_trace::HostWriter;

use crate::runtime::hypercall::{running_threads, saved_msrs};
use crate::runtime::spaces::{resolve_space_memory, AddressSpaceId};
use crate::runtime::Runtime;

impl Runtime {
    /// The tick of the next display event, or `None` while no GPU context
    /// exists.
    pub(super) fn next_display_event(&self) -> Option<GuestTicks> {
        self.hypervisor.groups().gpu().next_display_event()
    }

    /// Fires the display event that is due at the runtime's time, if any,
    /// and wakes or signals the threads that lv1's handler reaches.
    ///
    /// The runtime fires nothing while it holds a run-stopping refusal. A
    /// refusal of the event leaves the event due, and the next step stops
    /// the run with it.
    pub(super) fn fire_display_event(&mut self) {
        let due = self
            .next_display_event()
            .is_some_and(|tick| tick <= self.time);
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
        let running = running_threads(&self.registry, self.time, self.time_base);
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
    /// Panics in a debug build when the memory refuses the write.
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
