//! Routes register-file interrupt lines to lv1.
//!
//! When a batch applies on the full commit path, the runtime samples
//! every routed device interrupt once after any syscall. The sample comes
//! after the events due before the commit's tick. A decrementer that ends a
//! pause earlier in the step then ends it at its own tick, before the line.
//!
//! For a commit with no system call and no store to the area of an SPU, the
//! sample comes before the events due at the commit's tick. If a paused
//! thread's decrementer ends at that tick, the line ends the pause, because
//! lv1 drains the external interrupts before it tests the decrementer.
//!
//! CellGov chose these times, and no source gives them:
//! - A line rises at the end of the step that raised it.
//! - The interrupts that the areas of SPUs send at a tick come before the
//!   line, and the other external interrupts of the tick come after it.
//! - A system call, or a store to the area of an SPU, comes after the events
//!   due at its tick. The line of that commit then also comes after them, and
//!   a decrementer that ends at the tick ends the pause before the line.
//!
//! Facts: `topic:lv1.dispatch.interrupt_order`.

use cellgov_event::UnitId;
use cellgov_lv1::{DeviceInterrupt, DeviceInterruptAnswer};
use cellgov_mem::Line;
use cellgov_time::GuestTicks;

use crate::runtime::hypercall::{running_threads, saved_msrs};
use crate::runtime::spaces::{resolve_space_memory, AddressSpaceId};
use crate::runtime::unit_clocks::FiredEvents;
use crate::runtime::Runtime;

impl Runtime {
    /// Samples the device lines after the commit of a batch of `source` that
    /// applied, and returns the events that it fired ahead of the sample.
    ///
    /// Those events are the ones due before the commit's tick that
    /// [`Self::fire_due_events`] can fire. The runtime samples no line when it
    /// holds a run-stopping refusal, also one that such an event latched.
    ///
    /// Before the call, the caller syncs the unit clocks at the commit's tick.
    /// The call syncs them again after the sample, which can wake a unit.
    pub(in crate::runtime) fn sample_device_lines_after_earlier_events(
        &mut self,
        source: UnitId,
    ) -> FiredEvents {
        let mut fired = FiredEvents::default();
        if self.hypervisor.device_lines().is_empty() || self.landed_refusal().is_some() {
            return fired;
        }
        if let Some(before) = self.time.raw().checked_sub(1) {
            fired = self.fire_due_events(GuestTicks::new(before));
            if self.landed_refusal().is_some() {
                return fired;
            }
        }
        self.sample_device_lines(source);
        self.wake_reservation_lost_waiters();
        self.registry.sync_clocks(self.time);
        fired
    }

    /// Gives the hypervisor the line of each routed device interrupt.
    ///
    /// The interrupts go in the order of
    /// [`cellgov_lv1::DeviceLines::sample`], which also gives the lines that
    /// did not change. Thus a new binding sees a line that is already high. A
    /// refused event ends the pass and stops the next step.
    ///
    /// The register files and lv1's memory are at real addresses, in the
    /// boot address space. The event's writes carry `source`, the unit
    /// whose commit sampled the line.
    fn sample_device_lines(&mut self, source: UnitId) {
        let lines = self.hypervisor.device_lines();
        let storage = resolve_space_memory(&self.memory, &self.spaces, AddressSpaceId::BOOT);
        for (interrupt, line) in lines.sample(storage) {
            if !self.raise_device_line(source, interrupt, line) {
                return;
            }
        }
    }

    /// Gives the hypervisor `line` for the device interrupt `interrupt`,
    /// and applies the event's answer. Returns `false` when the
    /// hypervisor refuses the event. It keeps the refusal.
    fn raise_device_line(&mut self, source: UnitId, interrupt: u64, line: Line) -> bool {
        let device = DeviceInterrupt {
            interrupt,
            line,
            unit: source,
            tick: self.time,
        };
        let msrs = saved_msrs(&self.registry);
        let paused = self.hypervisor.groups().interrupt().paused();
        let running = running_threads(&self.registry, paused, self.time, self.time_base);
        let storage = resolve_space_memory(&self.memory, &self.spaces, AddressSpaceId::BOOT);
        match self
            .hypervisor
            .raise_device_interrupt(&device, storage, &msrs, &running)
        {
            Ok(Some(answer)) => {
                self.apply_device_answer(source, &answer);
                true
            }
            Ok(None) => true,
            Err(_) => false,
        }
    }

    /// Applies `answer` as a hypercall's answer applies its writes, its
    /// woken threads and its signalled threads.
    pub(in crate::runtime) fn apply_device_answer(
        &mut self,
        source: UnitId,
        answer: &DeviceInterruptAnswer,
    ) {
        self.land_hypervisor_writes(AddressSpaceId::BOOT, source, &answer.effects);
        for resume in &answer.resumed {
            self.resume_paused_thread(resume);
        }
        for interrupt in &answer.interrupted {
            self.interrupt_running_thread(interrupt);
        }
    }
}
