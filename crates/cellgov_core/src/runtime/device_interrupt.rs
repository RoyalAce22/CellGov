//! The delivery of a device's interrupt request line to lv1.
//!
//! A device register file can give the state of the device's line from
//! its words ([`cellgov_mem::Line`]). The run routes a file's line to a
//! device interrupt id ([`Runtime::route_register_line`]). After the
//! staging drain of each committed batch, the runtime samples the line
//! of each routed file and gives it to the hypervisor's device entry:
//! - it samples every routed line, in the order of the file's lowest
//!   real address, and not only the lines that changed. So an outlet
//!   that hypercall 120 bound later still sees a line that was already
//!   high;
//! - it samples after the batch's system call, so a bind or an end of
//!   interrupt in the batch counts;
//! - a batch that did not apply has no drain, and so no sample;
//! - nothing lands after a run-stopping refusal. A refusal of the device
//!   entry ends the sample, and the next step stops the run with it.
//!
//! The commit's fast path samples nothing. Its batch has no effect and no
//! system call, so it changes no line, no binding and no pending byte,
//! and the sample would repeat the last one.

use cellgov_event::UnitId;
use cellgov_lv1::{DeviceInterrupt, DeviceInterruptAnswer};
use cellgov_mem::Line;

use crate::runtime::hypercall::{running_threads, saved_msrs};
use crate::runtime::spaces::{resolve_space_memory, AddressSpaceId};
use crate::runtime::Runtime;

impl Runtime {
    /// Gives the hypervisor the line of each routed register file, after
    /// the commit of a batch of `source` that applied.
    ///
    /// The register files and lv1's memory are at real addresses, in the
    /// boot address space. The event's writes carry `source`, the unit
    /// whose commit sampled the line.
    pub(in crate::runtime) fn sample_device_lines(&mut self, source: UnitId) {
        if self.line_interrupts.is_empty() {
            return;
        }
        let storage = resolve_space_memory(&self.memory, &self.spaces, AddressSpaceId::BOOT);
        let routed: Vec<(u64, Line)> = storage
            .register_lines()
            .into_iter()
            .filter_map(|(base, line)| Some((*self.line_interrupts.get(&base)?, line)))
            .collect();
        for (interrupt, line) in routed {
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
        let running = running_threads(&self.registry, self.time, self.time_base);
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
    fn apply_device_answer(&mut self, source: UnitId, answer: &DeviceInterruptAnswer) {
        self.land_hypervisor_writes(AddressSpaceId::BOOT, source, &answer.effects);
        for resume in &answer.resumed {
            self.resume_paused_thread(resume);
        }
        for interrupt in &answer.interrupted {
            self.interrupt_running_thread(interrupt);
        }
    }
}
