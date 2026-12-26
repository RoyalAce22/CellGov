//! Runs the steps of a type 1 SPE's program segment request at their guest
//! times.
//!
//! The hypervisor holds the request and the time of its next step as part of
//! its SPE state, so a snapshot and the state hash cover them. While the SPE
//! waits for a block, the request has no next step. The runtime then looks
//! for the next command at each point where memory can start to hold it:
//! - after the batch of a commit;
//! - after the system call of a commit, if it makes one;
//! - after the events of one pass, before the timer wakes;
//! - after the transfers that the exit of an SPU thread lands.

use cellgov_effects::Effect;
use cellgov_event::UnitId;
use cellgov_lv1::SegmentEvent;
use cellgov_time::GuestTicks;
use cellgov_trace::HostWriter;

use crate::runtime::hypercall::{running_threads, saved_msrs};
use crate::runtime::spaces::{resolve_space_memory, AddressSpaceId};
use crate::runtime::Runtime;

impl Runtime {
    /// The tick of the next step of a program segment request, or `None`
    /// while no request has one.
    pub(super) fn next_segment_event(&self) -> Option<GuestTicks> {
        self.hypervisor.groups().spe().segments().next_event()
    }

    /// Whether a step of a program segment request is due at the runtime's
    /// time.
    pub(super) fn segment_event_is_due(&self) -> bool {
        self.next_segment_event()
            .is_some_and(|tick| tick <= self.time)
    }

    /// Runs the step of a program segment request that is due at the
    /// runtime's time, if any.
    ///
    /// The runtime runs none while it holds a run-stopping refusal. A
    /// refusal of the step leaves it due, and the run stops with that
    /// refusal. A step lands nothing in that case.
    pub(super) fn fire_segment_event(&mut self) {
        if !self.segment_event_is_due() || self.landed_refusal().is_some() {
            return;
        }
        // The SPE makes the writes. They name the unit that ran last.
        let unit = self.last_scheduled_unit.unwrap_or(UnitId::new(0));
        let event = SegmentEvent {
            unit,
            tick: self.time,
        };
        let msrs = saved_msrs(&self.registry);
        let paused = self.hypervisor.groups().interrupt().paused();
        let running = running_threads(&self.registry, paused, self.time, self.time_base);
        let memory = resolve_space_memory(&self.memory, &self.spaces, AddressSpaceId::BOOT);
        let Ok(Some(answer)) = self
            .hypervisor
            .step_segment_request(&event, memory, &msrs, &running)
        else {
            return;
        };
        for effect in &answer.effects {
            self.land_segment_write(effect);
        }
        for resume in &answer.resumed {
            self.resume_paused_thread(resume);
        }
        for interrupt in &answer.interrupted {
            self.interrupt_running_thread(interrupt);
        }
    }

    /// Lands one write of a step. No unit made the write, so each unit that
    /// holds a reservation on its granule loses it.
    ///
    /// The messages give the range of a failed write and none of its bytes,
    /// which can be the plain bytes of a program.
    ///
    /// # Panics
    ///
    /// Panics in a debug build in these cases:
    /// - `effect` is not an [`Effect::SharedWriteIntent`];
    /// - the memory refuses the write.
    fn land_segment_write(&mut self, effect: &Effect) {
        let Effect::SharedWriteIntent { range, bytes, .. } = effect else {
            debug_assert!(false, "a program segment step carries another effect");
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
            let at = range.start().raw();
            debug_assert!(false, "a program segment write at {at:#x} failed: {err}");
            self.lv2_host.log_invariant_break(
                "segment_load.write_failed",
                format_args!("a program segment write at {at:#x} failed: {err}"),
            );
        }
    }

    /// Gives each SPE that waits for a block the command that memory holds
    /// for it now. The hypervisor keeps a refusal, and the next step stops
    /// the run with it.
    pub(super) fn find_segment_commands(&mut self) {
        if self.landed_refusal().is_some() {
            return;
        }
        let memory = resolve_space_memory(&self.memory, &self.spaces, AddressSpaceId::BOOT);
        let _ = self.hypervisor.find_segment_commands(self.time, memory);
    }
}
