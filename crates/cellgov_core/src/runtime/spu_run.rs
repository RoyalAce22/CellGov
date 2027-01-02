//! The run of the SPU behind the area of a physical SPU.
//!
//! The unit takes its steps in the runtime's schedule, as each other unit
//! does. This module starts it, and follows each commit:
//! 1. The windows of the area get the bytes that the unit's own
//!    instructions wrote and the registers that its step changed. An MFC
//!    command that the step queued changes `MFC_CNTL`.
//! 2. A step that stopped the unit sets the interrupt status bit of the
//!    stop. A step that wrote the outbound interrupt mailbox sets the
//!    mailbox bit of class 2.
//! 3. Each class sends its interrupt when its status shares a bit with the
//!    mask that lv1 keeps for the class. The step of an SPU sets a status
//!    bit, and so does a store of the kernel that empties the mailbox.
//!
//! The commit of a hypercall sends nothing here. A hypercall makes an
//! interrupt due when it stores to the mask or the status register of a
//! class, and the two registers then share a bit. The answer of the
//! hypercall sends that interrupt, and the hypervisor records the packet in
//! [`cellgov_lv1::SentInterruptState`]. The same commit holds no store of the
//! kernel to an area. The PPU ends its step at a store that reaches a mapped
//! window, in `PpuExecutionUnit::ends_after`, so a later `sc` runs in its own
//! step.
//!
//! CellGov chose these times, and no source gives them:
//! - The SPU starts at the commit of the store or of the MFC proxy command
//!   that starts it, with no delay.
//! - The SPU stops at the commit of the store of a stop request. It
//!   finishes no instruction after that commit.
//!
//! The area shows a step of the SPU at the tick at which the step ends, and
//! an interrupt reaches lv1 at that tick too; see [`super::held_inputs`]. Until
//! then the area hides the local store writes, the stop, the messages and the
//! empty inbound mailbox that the step made; see
//! [`super::held_inputs::KeptSpuStep`]. A stop request that finds a kept step
//! shows it at its own commit. If the step ends after that commit, the commit of
//! the request sends its interrupts. The step is a unit of CellGov
//! and not of the console, so the console has no such wait. CellGov adds no
//! delay between the end of the step and the interrupt. The console's delay is
//! not measured.
//!
//! Facts: `topic:hw.spu.area_start`, `topic:hw.spu.privilege_1`.

use cellgov_event::UnitId;
use cellgov_exec::{ProblemStateError, RestartError};
use cellgov_lv1::{EnabledSpe, SpeInterruptClass, SpuInterrupt};
use cellgov_mem::{ByteRange, GuestAddr};
use cellgov_ps3_abi::hw::spu::{SPU_STATUS_C, SPU_STATUS_H, SPU_STATUS_I, SPU_STATUS_P};
use cellgov_ps3_abi::hw::spu_privilege_1::INT_STAT_HALT;
use cellgov_ps3_abi::lv2::spu::raw_spu;
use cellgov_trace::HostWriter;

use super::held_inputs::KeptSpuStep;
use super::hypercall::{running_threads, saved_msrs};
use super::spaces::{resolve_space_memory, AddressSpaceId};
use super::spu_area::{SpuArea, SpuAreas};
use super::unit_clocks::FiredEvents;
use super::Runtime;

impl SpuAreas {
    /// The physical SPU whose area holds `unit`.
    pub(super) fn spu_of(&self, unit: UnitId) -> Option<u64> {
        let mut areas = self.0.iter();
        areas.find_map(|(&spu, area)| (area.unit == unit).then_some(spu))
    }

    /// The first of the `len` bytes at `lsa` that nothing wrote in the
    /// local store of `unit`. `None` for a unit behind no area.
    pub(super) fn unsourced_put_byte(&self, unit: UnitId, lsa: u32, len: u32) -> Option<u64> {
        let area = self.0.get(&self.spu_of(unit)?)?;
        let start = u64::from(lsa);
        area.written.first_unwritten(start, start + u64::from(len))
    }
}

/// The interrupt class and the status bits that a stop with the
/// `SPU_Status` word `status` sets.
///
/// [CBEA p:268 s:21.5.3] A stop-and-signal instruction sets S of class 2, and a halt instruction sets H.
/// [CBEA p:264 s:21.5.1] An illegal channel access and an invalid instruction each set SE of class 0.
fn stop_interrupts(status: u32) -> [(u32, u64); 2] {
    let bit = |cause: u32, bit: u64| if status & cause != 0 { bit } else { 0 };
    [
        (
            raw_spu::CLASS_ERROR,
            bit(SPU_STATUS_C | SPU_STATUS_I, raw_spu::INT_STAT_SPU_ERROR),
        ),
        (
            raw_spu::CLASS_APPLICATION,
            bit(SPU_STATUS_P, raw_spu::INT_STAT_STOP_AND_SIGNAL) | bit(SPU_STATUS_H, INT_STAT_HALT),
        ),
    ]
}

impl Runtime {
    /// Starts the SPU `spu` at the address in its `SPU_NPC`. The start of a
    /// running SPU changes nothing.
    ///
    /// CellGov starts each register of a new SPU at 0. No source gives what
    /// lv1's boot reset leaves in them. They keep their words when lv1 takes
    /// the SPU back; see `spu_reset.rs`.
    ///
    /// # Errors
    ///
    /// Returns the refusal of a unit that cannot start.
    pub(super) fn start_spu(&mut self, spu: u64) -> Result<(), ProblemStateError> {
        let Some(area) = self.spu_areas.0.get_mut(&spu) else {
            return Err(ProblemStateError::UnknownUnit);
        };
        area.started = true;
        let unit = area.unit;
        // The stop comes at the end of the kept step, so the SPU still runs.
        if self.held_inputs.spu_stops_after(unit, self.time) {
            return Ok(());
        }
        match self.restart_unit(unit) {
            Ok(()) => {
                self.step_woke_others = true;
                Ok(())
            }
            Err(RestartError::NotStopped) => Ok(()),
            Err(RestartError::Retired) => Err(ProblemStateError::Retired),
            Err(RestartError::UnknownUnit) => Err(ProblemStateError::UnknownUnit),
        }
    }

    /// Stops `unit`, the SPU `spu`, at a stop request. If the runtime keeps a
    /// step of the SPU, the area shows that step first, because a stopped SPU
    /// changes nothing after its stop.
    ///
    /// The interrupts of a step that ended by now stay at the tick of its end.
    /// The commit of the request sends the interrupts of a later step.
    ///
    /// [CBEA p:92 s:8.5.1] After a stop request, the SPU issues no instruction.
    /// [CBEA p:94 s:8.5.2] The status of a stopped SPU stays the same until software changes it.
    ///
    /// # Errors
    ///
    /// Returns the refusal of [`Self::request_unit_stop`].
    pub(super) fn stop_spu(&mut self, spu: u64, unit: UnitId) -> Result<(), ProblemStateError> {
        if let Some((end, step)) = self.held_inputs.take_spu_step(unit) {
            self.show_kept_spu_step(unit, step);
            if end <= self.time {
                let due = self.due_spu_interrupts(unit).into_iter();
                let due = due.filter(|due| due.spu == spu);
                let due = due.map(|due| (due.spu, due.class)).collect();
                self.held_inputs.keep_spu_interrupts(unit, end, due);
            }
        }
        self.request_unit_stop(unit)
    }

    /// Follows the commit of a step of `source`, or the later answer of a
    /// hypercall that the runtime kept from that step. Shows what the step of
    /// an SPU changed, and sends each interrupt that the commit made due.
    /// `hypercall` says that the step made a hypercall, whose answer sends
    /// the interrupts that it made due; see the module.
    ///
    /// The interrupts come after the events due before the commit's tick. The
    /// call returns the events that it fired ahead of them. While a runnable
    /// clock is before the tick, the runtime keeps the step of an SPU, and the
    /// interrupts that the store of another unit made due.
    ///
    /// The caller passes a commit whose batch applied. The step of an SPU
    /// parks before the call, so `SPU_Status` shows the wait.
    pub(super) fn follow_spu_areas(&mut self, source: UnitId, hypercall: bool) -> FiredEvents {
        let mut fired = FiredEvents::default();
        if self.spu_areas.0.is_empty() || self.landed_refusal().is_some() {
            return fired;
        }
        self.drop_inputs_of_spus_taken_back();
        self.record_spus_taken_back();
        if let Some(spu) = self.spu_areas.spu_of(source) {
            if self.keep_spu_step(source) {
                return fired;
            }
            self.show_spu_step(spu, source);
        }
        if hypercall {
            for interrupt in self.due_spu_interrupts(source) {
                self.log_interrupt_left_by_hypercall(&interrupt);
            }
            return fired;
        }
        let due = self.due_spu_interrupts(source);
        if due.is_empty() {
            return fired;
        }
        let due = due.iter().map(|due| (due.spu, due.class)).collect();
        if self.keep_spu_interrupts_behind_earlier_events(source, due, &mut fired) {
            return fired;
        }
        self.send_spu_interrupts(source);
        fired
    }

    /// Shows the kept step `step` of `unit` in its area.
    ///
    /// A store after the end of the step can start the SPU again, or fill its
    /// mailbox, before the area shows the step. The area still gets the status
    /// bits of the step.
    pub(super) fn show_kept_spu_step(&mut self, unit: UnitId, step: KeptSpuStep) {
        let Some(spu) = self.spu_areas.spu_of(unit) else {
            return;
        };
        if let Some(area) = self.spu_areas.0.get_mut(&spu) {
            for (class, bits) in step.stop.map(stop_interrupts).into_iter().flatten() {
                area.interrupts.0[class as usize] |= bits;
            }
            if step.emptied {
                // [CBEA p:268 s:21.5.3] The bit is set when the inbound mailbox holds less than the threshold.
                area.interrupts.0[raw_spu::CLASS_APPLICATION as usize] |=
                    raw_spu::INT_STAT_MAILBOX_THRESHOLD;
            }
        }
        self.show_spu_step(spu, unit);
    }

    /// Takes back what the area of `spu` did not show yet of the steps of
    /// `unit`: its stores to the local store, its interrupt message pulse and
    /// the address of its last MFC command.
    ///
    /// The window still has the bytes from before those steps.
    pub(super) fn undo_unshown_spu_step(&mut self, spu: u64, unit: UnitId) {
        let Some(window) = self.spu_areas.0.get(&spu).map(|area| area.at.area) else {
            return;
        };
        let Ok(target) = self.registry.unit_mut(unit) else {
            return;
        };
        target.take_out_intr_mbox_interrupt();
        target.take_mfc_address();
        for (at, len) in target.drain_local_store_writes() {
            let start = GuestAddr::new(window + u64::from(at));
            let shown = ByteRange::new(start, u64::from(len));
            let bytes = shown.and_then(|shown| self.memory.read(shown));
            let landed = bytes.is_some_and(|bytes| target.land_local_store(at, &bytes).is_ok());
            debug_assert!(
                landed,
                "the SPU's own store at 0x{at:x} stays in its local store after lv1 took the SPU back"
            );
        }
    }

    /// Logs a broken invariant for `interrupt`, which a hypercall made due and
    /// its answer did not send.
    ///
    /// The interrupt stays due, so the next commit that is no hypercall sends
    /// it.
    fn log_interrupt_left_by_hypercall(&mut self, interrupt: &SpuInterrupt) {
        let SpuInterrupt { spu, class, .. } = interrupt;
        self.lv2_host.log_invariant_break(
            "runtime.spu_interrupt_left_by_hypercall",
            format_args!(
                "a hypercall made the class {class} interrupt of physical SPU {spu} due, and its \
                 answer did not send it"
            ),
        );
    }

    /// Shows the step that `unit` took behind the area of `spu`.
    fn show_spu_step(&mut self, spu: u64, unit: UnitId) {
        self.show_spu_stores(spu, unit);
        let translated = self.registry.get_mut(unit).and_then(|unit| {
            // The message itself holds the mailbox bit of the class 2 status
            // at 1, so the pulse has no other use.
            unit.take_out_intr_mbox_interrupt();
            unit.take_mfc_address()
        });
        // A stopped SPU takes no step, so this step made the stop.
        let stop = self.unit_stop_registers(unit).map(|stop| stop.status);
        if let Some(area) = self.spu_areas.0.get_mut(&spu) {
            area.mfc_dar = translated.or(area.mfc_dar);
            for (class, bits) in stop.map(stop_interrupts).into_iter().flatten() {
                area.interrupts.0[class as usize] |= bits;
            }
        }
        self.project_spu_area(spu);
    }

    /// Writes the bytes that the stores of `unit` wrote in its local store
    /// to the window of `spu`.
    pub(super) fn show_spu_stores(&mut self, spu: u64, unit: UnitId) {
        let Ok(target) = self.registry.unit_mut(unit) else {
            return;
        };
        for (at, len) in target.drain_local_store_writes() {
            let bytes = self
                .registry
                .get(unit)
                .and_then(|unit| unit.read_local_store(at, len).ok());
            debug_assert!(
                bytes.is_some(),
                "the SPU's own store at 0x{at:x} does not read back, so its area shows old bytes"
            );
            let Some(area) = self.spu_areas.0.get_mut(&spu) else {
                return;
            };
            let (start, len) = (u64::from(at), u64::from(len));
            area.written.insert(start, start + len);
            let window = ByteRange::new(GuestAddr::new(area.at.area + start), len);
            if let Some((window, bytes)) = window.zip(bytes) {
                self.host_write_spu_area(spu, HostWriter::SpuProblemState, window, &bytes);
            }
        }
    }

    /// Sends the interrupt of each class whose status shares a bit with its
    /// mask, once between two stores to the status register.
    ///
    /// The order of two interrupts of one commit is CellGov's choice: by
    /// logical SPE, then by class.
    ///
    /// [CBEA p:273 s:21.7] The SPU sends a packet when the status AND the mask is nonzero and no packet went out since the last store to the status register.
    pub(super) fn send_spu_interrupts(&mut self, source: UnitId) {
        for interrupt in self.due_spu_interrupts(source) {
            let msrs = saved_msrs(&self.registry);
            let paused = self.hypervisor.groups().interrupt().paused();
            let running = running_threads(&self.registry, paused, self.time, self.time_base);
            let storage = resolve_space_memory(&self.memory, &self.spaces, AddressSpaceId::BOOT);
            let raised = self
                .hypervisor
                .raise_spu_interrupt(&interrupt, storage, &msrs, &running);
            // The hypervisor keeps the refusal, which stops the run.
            let Ok(answer) = raised else {
                return;
            };
            self.apply_device_answer(source, &answer);
        }
    }

    /// Each interrupt that is due after the commit of `source`.
    ///
    /// An interrupt that the runtime keeps for a later tick is not due, unless
    /// a hypercall sent it in the meantime.
    fn due_spu_interrupts(&self, source: UnitId) -> Vec<SpuInterrupt> {
        let spes = self.hypervisor.groups().spe();
        let masks = spes.masks().masks();
        if masks.is_empty() {
            return Vec::new();
        }
        let sent = |spe: u64, class: usize| {
            let class = class as u64;
            spes.sent()
                .holds(cellgov_lv1::SpeInterruptClass { spe, class })
        };
        let due = |area: &SpuArea, spe: u64, class: usize| {
            let mask = masks.get(&(spe, class as u64)).map_or(0, |mask| mask.mask);
            !sent(spe, class) && area.interrupts.0[class] & mask != 0
        };
        let kept = |spe: &EnabledSpe, class: usize| {
            let sent = SpeInterruptClass {
                spe: spe.spe,
                class: class as u64,
            };
            self.held_inputs.holds_spu_interrupt(spe.spu, class) && !spes.sent().holds(sent)
        };
        let enabled = spes.enabled().enabled().values();
        enabled
            .filter_map(|spe| Some((spe, self.spu_areas.0.get(&spe.spu)?)))
            .flat_map(|(spe, area)| {
                let classes = 0..area.interrupts.0.len();
                classes
                    .filter(move |&class| due(area, spe.spe, class) && !kept(spe, class))
                    .map(|class| SpuInterrupt {
                        spu: spe.spu,
                        class,
                        status: area.interrupts.0[class],
                        unit: source,
                        tick: self.time,
                    })
            })
            .collect()
    }
}

#[cfg(test)]
#[path = "tests/spu/spu_run_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/spu/spu_area_hypercall_tests.rs"]
mod hypercall_tests;
