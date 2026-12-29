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
//! interrupt due when it stores a mask over a status that is already set.
//! The answer of the hypercall owns that interrupt, and this module marks
//! it as sent. The same commit holds no store of the kernel to an area. The
//! PPU ends its step at a store that reaches a mapped window, in
//! `PpuExecutionUnit::ends_after`, so a later `sc` runs in its own step.
//!
//! CellGov chose these times, and no source gives them:
//! - The SPU starts at the commit of the store or of the MFC proxy command
//!   that starts it, with no delay.
//! - The SPU stops at the commit of the store of a stop request. It
//!   finishes no instruction after that commit.
//! - An interrupt reaches lv1 at the commit that sets its status bit.
//!
//! Facts: `topic:hw.spu.area_start`, `topic:hw.spu.privilege_1`.

use cellgov_event::UnitId;
use cellgov_exec::{ProblemStateError, RestartError};
use cellgov_lv1::SpuInterrupt;
use cellgov_mem::{ByteRange, GuestAddr};
use cellgov_ps3_abi::hw::spu::{
    MFC_RD_TAG_STAT, SPU_RD_IN_MBOX, SPU_STATUS_C, SPU_STATUS_H, SPU_STATUS_I, SPU_STATUS_P,
};
use cellgov_ps3_abi::hw::spu_privilege_1::INT_STAT_HALT;
use cellgov_ps3_abi::lv2::spu::raw_spu;
use cellgov_trace::HostWriter;

use super::hypercall::{running_threads, saved_msrs};
use super::spaces::{resolve_space_memory, AddressSpaceId};
use super::spu_area::{SpuArea, SpuAreas};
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
    /// lv1's reset leaves in them.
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

    /// Follows the commit of a step of `source`: shows what the step of an
    /// SPU changed, and sends each interrupt that the commit made due.
    /// `hypercall` says that the step made a hypercall, whose commit only
    /// marks the interrupt as sent; see the module.
    ///
    /// The caller passes a commit whose batch applied. The step of an SPU
    /// parks before the call, so `SPU_Status` shows the wait.
    pub(super) fn follow_spu_areas(&mut self, source: UnitId, hypercall: bool) {
        if self.spu_areas.0.is_empty() || self.landed_refusal().is_some() {
            return;
        }
        self.record_spus_taken_back();
        if let Some(spu) = self.spu_areas.spu_of(source) {
            self.show_spu_step(spu, source);
        }
        if hypercall {
            for interrupt in self.due_spu_interrupts(source) {
                self.mark_spu_interrupt_sent(&interrupt);
            }
        } else {
            self.send_spu_interrupts(source);
        }
    }

    /// Keeps that the SPU sent the interrupt of a class. The class sends no
    /// other one before the next store to its status register.
    fn mark_spu_interrupt_sent(&mut self, interrupt: &SpuInterrupt) {
        if let Some(area) = self.spu_areas.0.get_mut(&interrupt.spu) {
            area.packets[interrupt.class] = true;
        }
    }

    /// Shows the step that `unit` took behind the area of `spu`.
    fn show_spu_step(&mut self, spu: u64, unit: UnitId) {
        if self.spu_areas.0.get(&spu).is_none_or(|area| area.released) {
            return;
        }
        self.show_spu_stores(spu, unit);
        let translated = self.registry.get_mut(unit).and_then(|unit| {
            // The message itself holds the mailbox bit of the class 2 status
            // at 1, so the pulse has no other use.
            unit.take_out_intr_mbox_interrupt();
            unit.take_mfc_address()
        });
        // A stopped SPU takes no step, so this step made the stop.
        let stop = self.unit_stop_registers(unit).map(|stop| stop.status);
        let counts_0 = [MFC_RD_TAG_STAT, SPU_RD_IN_MBOX]
            .map(|channel| (channel, self.spu_channel_counts_0(spu, channel)));
        if let Some(area) = self.spu_areas.0.get_mut(&spu) {
            area.mfc_dar = translated.or(area.mfc_dar);
            for (class, bits) in stop.map(stop_interrupts).into_iter().flatten() {
                area.interrupts.0[class as usize] |= bits;
            }
            // The step can take the last entry of these channels. No source
            // gives the data that the entry leaves.
            for (channel, _) in counts_0.into_iter().filter(|&(_, empty)| empty) {
                area.channels.data &= !(1 << channel);
            }
        }
        self.project_spu_area(spu);
    }

    /// Writes the bytes that the stores of `unit` wrote in its local store
    /// to the window of `spu`.
    fn show_spu_stores(&mut self, spu: u64, unit: UnitId) {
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
    fn send_spu_interrupts(&mut self, source: UnitId) {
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
            self.mark_spu_interrupt_sent(&interrupt);
        }
    }

    /// Each interrupt that is due after the commit of `source`.
    fn due_spu_interrupts(&self, source: UnitId) -> Vec<SpuInterrupt> {
        let spes = self.hypervisor.groups().spe();
        let masks = spes.masks().masks();
        if masks.is_empty() {
            return Vec::new();
        }
        let due = |area: &SpuArea, spe: u64, class: usize| {
            let mask = masks.get(&(spe, class as u64)).map_or(0, |mask| mask.mask);
            !area.released && !area.packets[class] && area.interrupts.0[class] & mask != 0
        };
        let enabled = spes.enabled().enabled().values();
        enabled
            .filter_map(|spe| Some((spe, self.spu_areas.0.get(&spe.spu)?)))
            .flat_map(|(spe, area)| {
                let classes = 0..area.packets.len();
                classes
                    .filter(move |&class| due(area, spe.spe, class))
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
#[path = "tests/spu_run_tests.rs"]
mod tests;
