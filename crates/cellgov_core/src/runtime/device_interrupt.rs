//! Routes register-file interrupt lines to lv1.
//!
//! When a batch applies on the full commit path, the runtime samples
//! every routed device interrupt once after any syscall. The sample comes
//! after the events due before the commit's tick. A decrementer that ends a
//! pause earlier in the step then ends it at its own tick, before the line.
//!
//! While a runnable clock is before the commit's tick, an event there can
//! still wait. The runtime then keeps the lines that the step made high or
//! unknown, and hands them over at the head of the events of that tick; see
//! [`super::held_inputs`]. The lines of a step with a hypercall go after the
//! call instead. A sample or a hypercall at an earlier tick finds the
//! level from before that step. After a commit at an earlier tick changed the
//! line, it finds the line of the register file.
//! A commit at an earlier tick that lowers the line does not take its event
//! away.
//!
//! For a commit with no system call and no store to the area of an SPU, the
//! sample comes before the events due at the commit's tick. If a paused
//! thread's decrementer ends at that tick, the line ends the pause, because
//! lv1 drains the external interrupts before it tests the decrementer.
//!
//! CellGov chose these times, and no source gives them:
//! - A line that a step raises rises at the end of the step. When the end of
//!   a device's action raises a line, the line rises at the tick of that end;
//!   see [`super::device_timer`].
//! - The interrupts that the areas of SPUs send at a tick come before the
//!   line, and the other external interrupts of the tick come after it.
//! - While no runnable clock is before the tick, a system call, or a store to
//!   the area of an SPU, comes after the events due at its tick. The line of
//!   that commit then also comes after them, and a decrementer that ends at
//!   the tick ends the pause before the line.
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
    /// applied, and returns the events that it fired ahead of the sample. The
    /// lines go to the hypervisor, or wait for a runnable clock.
    ///
    /// Those events are the ones due before the commit's tick that
    /// [`Self::fire_due_events`] can fire. The runtime samples no line when it
    /// holds a run-stopping refusal, also one that such an event latched.
    ///
    /// The kept lines and SPU interrupts of the commit's tick go before the
    /// sample, which can also find a kept line high.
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
        if self.a_clock_is_behind() {
            self.keep_risen_lines(source);
            return fired;
        }
        self.hand_over_held_interrupts();
        if self.landed_refusal().is_none() {
            self.raise_device_lines(source, self.device_lines_at_time());
        }
        self.wake_reservation_lost_waiters();
        self.registry.sync_clocks(self.time);
        fired
    }

    /// The present line of each routed device interrupt, in the order of
    /// [`cellgov_lv1::DeviceLines::sample`].
    ///
    /// The register files are at real addresses, in the boot address space.
    pub(in crate::runtime) fn device_lines_now(&self) -> Vec<(u64, Line)> {
        let lines = self.hypervisor.device_lines();
        if lines.is_empty() {
            return Vec::new();
        }
        let storage = resolve_space_memory(&self.memory, &self.spaces, AddressSpaceId::BOOT);
        lines.sample(storage)
    }

    /// Gives the hypervisor each device interrupt of `lines` with its line,
    /// and returns whether the hypervisor refused none.
    ///
    /// The lines include those that did not change. Thus a new binding sees a
    /// line that is already high. A refused event ends the pass and stops the
    /// next step.
    ///
    /// The event's writes carry `source`, the unit whose commit gave the
    /// lines.
    pub(in crate::runtime) fn raise_device_lines(
        &mut self,
        source: UnitId,
        lines: Vec<(u64, Line)>,
    ) -> bool {
        lines
            .into_iter()
            .all(|(interrupt, line)| self.raise_device_line(source, interrupt, line))
    }

    /// Gives the hypervisor `line` for the device interrupt `interrupt`,
    /// and applies the event's answer. Returns `false` when the
    /// hypervisor refuses the event. The hypervisor keeps the refusal.
    pub(super) fn raise_device_line(&mut self, source: UnitId, interrupt: u64, line: Line) -> bool {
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
    ///
    /// The writes name `source`, but lv1 makes them for the interrupt. So
    /// `source` also loses its reservation on a granule that they reach.
    pub(in crate::runtime) fn apply_device_answer(
        &mut self,
        source: UnitId,
        answer: &DeviceInterruptAnswer,
    ) {
        let earlier = self.observations.host_writes.len();
        self.land_hypervisor_writes(AddressSpaceId::BOOT, source, &answer.effects);
        // [PPC-Book2 p:10 s:1.7.3.1] a store by another mechanism into the granule loses the reservation.
        for write in self.observations.host_writes.iter().skip(earlier) {
            let (start, length) = (write.range.start().raw(), write.range.length());
            self.reservations.clear_covering(start, length, None);
        }
        for resume in &answer.resumed {
            self.resume_paused_thread(resume);
        }
        for interrupt in &answer.interrupted {
            self.interrupt_running_thread(interrupt);
        }
    }
}
