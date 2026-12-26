//! Routes register-file interrupt lines to lv1.
//!
//! When a batch applies on the full commit path, the runtime samples
//! every routed device interrupt once after any syscall. It takes the
//! interrupts in ascending order of their lowest register file address.
//! [`cellgov_lv1::DeviceLines::sample`] gives the line that files share.
//! A pending refusal skips sampling.
//! Sampling unchanged lines lets new bindings see an already-high line.
//! A device-entry refusal ends sampling and stops the next step.

use cellgov_event::UnitId;
use cellgov_lv1::{DeviceInterrupt, DeviceInterruptAnswer};
use cellgov_mem::Line;

use crate::runtime::hypercall::{running_threads, saved_msrs};
use crate::runtime::spaces::{resolve_space_memory, AddressSpaceId};
use crate::runtime::Runtime;

impl Runtime {
    /// Gives the hypervisor the line of each routed device interrupt, after
    /// the commit of a batch of `source` that applied.
    ///
    /// The register files and lv1's memory are at real addresses, in the
    /// boot address space. The event's writes carry `source`, the unit
    /// whose commit sampled the line.
    pub(in crate::runtime) fn sample_device_lines(&mut self, source: UnitId) {
        let lines = self.hypervisor.device_lines();
        if lines.is_empty() {
            return;
        }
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
