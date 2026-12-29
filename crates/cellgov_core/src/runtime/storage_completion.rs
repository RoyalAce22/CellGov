//! Completes the requests of the disk and the Blu-ray drive at their guest
//! times.
//!
//! The hypervisor holds the requests and their times as part of its storage
//! state, so a snapshot and the state hash cover them.

use cellgov_effects::Effect;
use cellgov_event::UnitId;
use cellgov_lv1::StorageCompletion;
use cellgov_time::GuestTicks;
use cellgov_trace::HostWriter;

use crate::runtime::hypercall::{running_threads, saved_msrs};
use crate::runtime::spaces::{resolve_space_memory, AddressSpaceId};
use crate::runtime::Runtime;

impl Runtime {
    /// The tick of the next completion of the disk or the Blu-ray drive, or
    /// `None` while no request waits.
    pub(super) fn next_storage_completion(&self) -> Option<GuestTicks> {
        self.hypervisor.groups().storage().next_completion()
    }

    /// Whether a request of the disk or the drive is due at the runtime's
    /// time.
    pub(super) fn storage_completion_is_due(&self) -> bool {
        self.next_storage_completion()
            .is_some_and(|tick| tick <= self.time)
    }

    /// Completes one request of the disk or the drive that is due at the
    /// runtime's time, if any.
    ///
    /// The call lands what the device writes:
    /// - the sectors of a disk read;
    /// - the identification data of the disk;
    /// - the words of a drive query.
    ///
    /// It then wakes or interrupts the threads that lv1's event reaches. The
    /// event reads the memory with those bytes in place. The hypervisor takes
    /// the sectors of a write from the memory before the event.
    ///
    /// The runtime completes nothing while it holds a run-stopping refusal.
    /// A refusal of the completion leaves the request waiting, and the run
    /// stops with that refusal. A refusal can come from the event, or from the
    /// start of the device's next command. In those two cases, what the device
    /// writes is already in memory, and a write changed no sector.
    pub(super) fn fire_storage_completion(&mut self) {
        if !self.storage_completion_is_due() || self.landed_refusal().is_some() {
            return;
        }
        let event = StorageCompletion {
            // The device and lv1 make the writes. They name the unit that ran
            // last.
            unit: self.last_scheduled_unit.unwrap_or(UnitId::new(0)),
            tick: self.time,
        };
        let memory = resolve_space_memory(&self.memory, &self.spaces, AddressSpaceId::BOOT);
        let Ok(sectors) = self.hypervisor.due_sector_write(&event, memory) else {
            return;
        };
        if let Some(sectors) = sectors {
            self.land_storage_write(&sectors);
        }
        let msrs = saved_msrs(&self.registry);
        let paused = self.hypervisor.groups().interrupt().paused();
        let running = running_threads(&self.registry, paused, self.time, self.time_base);
        let memory = resolve_space_memory(&self.memory, &self.spaces, AddressSpaceId::BOOT);
        let Ok(Some(answer)) = self
            .hypervisor
            .complete_storage_request(&event, memory, &msrs, &running)
        else {
            return;
        };
        for effect in &answer.effects {
            self.land_storage_write(effect);
        }
        for resume in &answer.resumed {
            self.resume_paused_thread(resume);
        }
        for interrupt in &answer.interrupted {
            self.interrupt_running_thread(interrupt);
        }
    }

    /// Lands one write of a completion. No unit made the write, so each unit
    /// that holds a reservation on its granule loses it.
    ///
    /// # Panics
    ///
    /// Panics in a debug build in these cases:
    /// - `effect` is not an [`Effect::SharedWriteIntent`];
    /// - the memory refuses the write.
    fn land_storage_write(&mut self, effect: &Effect) {
        let Effect::SharedWriteIntent { range, bytes, .. } = effect else {
            debug_assert!(false, "a storage completion carries {effect:?}");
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
            debug_assert!(false, "a storage completion write failed: {err}");
            self.lv2_host.log_invariant_break(
                "storage_completion.write_failed",
                format_args!(
                    "a storage completion write at {:#x} failed: {err}",
                    range.start().raw()
                ),
            );
        }
    }
}
