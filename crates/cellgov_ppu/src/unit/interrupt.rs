//! Interrupt delivery for a thread with supervisor registers.
//!
//! Such a thread runs the console's kernel, which handles its own
//! interrupts. The thread takes each interrupt at the kernel's vector:
//! - an interrupt its instruction causes, except a machine check and
//!   `sc` with LEV = 1;
//! - the system call interrupt of `sc` with any other LEV;
//! - the external and decrementer interrupts, between two instructions,
//!   except a mediated external interrupt that CellGov's hypervisor
//!   returns to the interrupted instruction;
//! - the trace interrupt, after the instruction that it traces.
//!
//! `sc` with LEV = 1 yields a hypercall in either processor state.
//! Interrupt entry ends the batch. The next batch follows the new MSR,
//! whose IR and DR are 0. A thread with no supervisor registers keeps
//! the terminal fault of every interrupt.

use cellgov_effects::Effect;
use cellgov_exec::{
    CodeEvent, ExecutionContext, ExecutionStepResult, ExternalRaiser, InterruptRecord,
    LocalDiagnostics, YieldReason,
};
use cellgov_ps3_abi::hw::ppu_interrupt::{
    SRR1_EXTERNAL, SRR1_INTERRUPT_INFO, SRR1_MEDIATED_EXTERNAL, SRR1_TRACE, VECTOR_DECREMENTER,
    VECTOR_EXTERNAL, VECTOR_TRACE,
};
use cellgov_ps3_abi::hw::ppu_supervisor::{
    MSR_BE, MSR_BIT1, MSR_DR, MSR_EE, MSR_HV, MSR_INTERRUPT_CLEARED, MSR_IR, MSR_PR, MSR_SE, MSR_SF,
};
use cellgov_ps3_abi::lv1::interrupt_mask::external_interrupt_msr;

use super::batch::BatchEntry;
use super::ppu_unit::PpuExecutionUnit;
use crate::exec::{PpuFault, PpuInterrupt};
use crate::instruction::PpuInstruction;

/// The MSR at the vector of an interrupt that goes to the kernel without
/// lv1, taken with MSR `msr`.
///
/// lv1 runs the kernel with LPCR\[LPES\] = 0b01, so such an interrupt keeps
/// MSR\[HV\]. No machine check enters here, so it also keeps ME.
///
/// With that LPES, an external interrupt enters lv1, and its MSR at the
/// kernel's vector is [`external_interrupt_msr`].
///
/// [CBE-Handbook p:292 s:9.12] Table 9-40: a storage, segment, alignment, program, facility, decrementer or trace interrupt, and an `sc` with LEV = 0, clear BE, EE, FE0, FE1, FP, PR, SE, DR, IR and RI, set SF, keep ME, and keep HV unless both LPCR\[LPES\] bits are 0; an external interrupt sets HV when LPES bit 0 is 0.
///
/// Facts: `lv1.interrupt.interprocessor_interrupt_take.7`,
/// `lv1.interrupt.interprocessor_interrupt_take.8`.
fn entry_msr(msr: u64) -> u64 {
    (msr & !MSR_INTERRUPT_CLEARED) | MSR_SF
}

/// The SRR1 of an interrupt taken with MSR `msr`, whose own information
/// is `cause`.
///
/// [PPC-Book3 p:62 s:5.4] SRR1 bits 33:36 and 42:47 hold the interrupt's information, and every other bit holds the MSR.
pub(super) fn entry_srr1(msr: u64, cause: u64) -> u64 {
    (msr & !SRR1_INTERRUPT_INFO) | (cause & SRR1_INTERRUPT_INFO)
}

/// The MSR after an `hrfid` with HSRR1 `hsrr1`, from a thread with MSR
/// `msr`.
///
/// The bits that `hrfid` does not set are the interrupt information bits
/// of SRR1, so they keep their values.
///
/// [PPC-Book3 p:13 s:2.3] hrfid places the OR of HSRR1 bits 0 and 1 into MSR\[SF\], the OR of HSRR1 bit 49 with bits 48, 58 and 59 into MSR\[EE\], MSR\[IR\] and MSR\[DR\], and HSRR1 bits 1:32, 37:41, 49:57 and 60:63 into the same MSR bits.
fn hrfid_msr(hsrr1: u64, msr: u64) -> u64 {
    let mut next = (hsrr1 & !SRR1_INTERRUPT_INFO) | (msr & SRR1_INTERRUPT_INFO);
    if hsrr1 & (MSR_SF | MSR_BIT1) != 0 {
        next |= MSR_SF;
    }
    if hsrr1 & MSR_PR != 0 {
        next |= MSR_EE | MSR_IR | MSR_DR;
    }
    next
}

/// Whether a thread with MSR `msr` may take a mediated external
/// interrupt.
///
/// [CBE-Handbook p:276 s:9.7] Mediated external interrupts are enabled when MSR\[EE\] & (^(MSR\[HV\]) | MSR\[PR\]) is 1.
pub(super) fn mediated_enabled(msr: u64) -> bool {
    msr & MSR_EE != 0 && (msr & MSR_HV == 0 || msr & MSR_PR != 0)
}

/// The SRR0 of the trace interrupt that `insn` at `pc` causes, or `None`.
///
/// `insn` completed with no other interrupt. `msr_before` and `msr_after`
/// are the MSR before and after `insn`. The thread runs `next_pc` next.
///
/// [PPC-Book3 p:73 s:5.5.14] With MSR\[SE\] = 1 every instruction that completes successfully, except rfid and hrfid, causes a trace interrupt, and with MSR\[BE\] = 1 every completed branch; SRR0 is the next instruction.
/// [CBE-Handbook p:257 s:9.5.14] The PPE uses MSR\[SE\] after an mtmsrd, and an mtmsrd that changes SE from 0 to 1 sets SRR0 to the mtmsrd.
pub(super) fn trace_srr0(
    insn: &PpuInstruction,
    pc: u64,
    next_pc: u64,
    msr_before: u64,
    msr_after: u64,
) -> Option<u64> {
    let (rfid_or_hrfid, mtmsrd) = match *insn {
        PpuInstruction::PpePrivileged { raw } => {
            let form = (raw >> 26, (raw >> 1) & 0x3FF);
            (matches!(form, (19, 18 | 274)), form == (31, 178))
        }
        _ => (false, false),
    };
    if rfid_or_hrfid {
        return None;
    }
    let single_step = msr_after & MSR_SE != 0;
    let branch = msr_after & MSR_BE != 0 && insn.is_branch();
    if !single_step && !branch {
        return None;
    }
    let sets_se = mtmsrd && msr_before & MSR_SE == 0 && single_step;
    Some(if sets_se { pc } else { next_pc })
}

/// An interrupt that no instruction causes, which the thread takes
/// between two instructions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum BoundaryInterrupt {
    /// An external exception exists.
    External(ExternalRaiser),
    /// A mediated external exception exists: CellGov's hypervisor set
    /// LPCR\[MER\] for the thread.
    Mediated,
    /// The decrementer is negative.
    Decrementer,
}

impl BoundaryInterrupt {
    /// The interrupt registers when the thread takes this interrupt
    /// ahead of the instruction at `pc`.
    ///
    /// [PPC-Book3 p:69 s:5.5.7] An external interrupt sets SRR0 to the instruction the processor would execute next.
    /// [CBE-Handbook p:255 s:9.5.11] A decrementer interrupt sets SRR0 to the instruction the processor would execute next.
    ///
    /// A direct external interrupt that lv1's return raised sets no SRR1 bit.
    /// One that lv1's handler raised sets [`SRR1_EXTERNAL`].
    ///
    /// A mediated external interrupt reaches the kernel's external vector
    /// with SRR0 = the interrupted address and the SRR1 bits
    /// [`SRR1_MEDIATED_EXTERNAL`] of the HSRR1 that lv1 saved.
    ///
    /// Facts: `topic:hw.ppu_interrupt.mediated_external_interrupt`,
    /// `lv1.interrupt.external_srr1.bit_33`, `lv1.interrupt.external_srr1.bits_33_and_42`,
    /// `lv1.interrupt.external_srr1.return_raise`.
    fn record(self, pc: u64) -> InterruptRecord {
        InterruptRecord {
            vector: match self {
                Self::External(_) | Self::Mediated => VECTOR_EXTERNAL,
                Self::Decrementer => VECTOR_DECREMENTER,
            },
            srr0: pc,
            srr1: match self {
                Self::Mediated => SRR1_MEDIATED_EXTERNAL,
                Self::External(ExternalRaiser::Handler) => SRR1_EXTERNAL,
                Self::External(ExternalRaiser::Return) | Self::Decrementer => 0,
            },
            dsisr: None,
            dar: None,
        }
    }
}

impl PpuExecutionUnit {
    /// The interrupt the thread takes at the kernel's vector for `fault`,
    /// or `None` when `fault` ends the thread.
    ///
    /// These faults end the thread:
    /// - every fault of a thread with no supervisor registers;
    /// - a CellGov stop;
    /// - a machine check: the 4.93 kernel's machine check vector loops on
    ///   itself, so CellGov keeps the stop.
    ///
    /// No step faults with the system call interrupt: every `sc` yields.
    pub(super) fn delivered_interrupt(&self, fault: &PpuFault) -> Option<PpuInterrupt> {
        if !self.translates() {
            return None;
        }
        match fault.interrupt()? {
            PpuInterrupt::MachineCheck | PpuInterrupt::SystemCall { .. } => None,
            interrupt => Some(*interrupt),
        }
    }

    /// Takes `interrupt`, which the instruction at `pc` caused, at its
    /// vector, and yields at the interrupt boundary.
    ///
    /// The instruction is the first of its batch. The unit restores the
    /// state at batch entry, so the instruction leaves no state. The one
    /// exception is a load multiple or load string, which keeps the GPRs
    /// that it loaded before the interrupt when `keep` is true. The
    /// reservation stays. The instruction's only effects are:
    /// - the page table reads and the R and C writes of its table searches;
    /// - the time base read of the boundary test;
    /// - the fetch of the word at `pc`, when the fetch read it;
    /// - the reads of the GPRs that it keeps.
    ///
    /// The vector and the SRR1 cause bits depend on the fetched word. The
    /// step publishes that fetch, as a retired instruction does. A write
    /// to the word by another unit then does not commute with the step.
    ///
    /// [PPC-Book3 p:63 s:5.4] Interrupts do not clear reservations.
    pub(super) fn interrupt_yield(
        &mut self,
        entry: &BatchEntry,
        effects: &mut Vec<Effect>,
        pc: u64,
        interrupt: &PpuInterrupt,
        keep: bool,
    ) -> ExecutionStepResult {
        debug_assert_eq!(
            self.retirement_counter, entry.retired,
            "a retired instruction would be rewound"
        );
        // The boundary test ahead of the instruction read the time base,
        // and the read stays.
        let clock = (self.state.clock_read, self.state.tb);
        self.rewind_to_fault(entry, effects, keep);
        (self.state.clock_read, self.state.tb) = clock;
        if interrupt.fetched_word() {
            self.note_fetch(pc);
        }
        self.hand_back_break_skip(pc);
        self.note_entry_context_sync(entry);
        let record = interrupt.record(pc);
        self.boundary_yield(entry, effects, pc, record)
    }

    /// Takes the system call interrupt of the `sc` at `pc`, which
    /// retired with LEV `lev`, and yields at the interrupt boundary.
    ///
    /// The kernel runs the call in its own instructions, so the issue
    /// model charges no LV2 round trip.
    pub(super) fn system_call_yield(
        &mut self,
        entry: &BatchEntry,
        effects: &mut Vec<Effect>,
        pc: u64,
        lev: u8,
    ) -> ExecutionStepResult {
        self.timing.drop_pending_syscall();
        let record = PpuInterrupt::SystemCall { lev }.record(pc);
        self.boundary_yield(entry, effects, pc, record)
    }

    /// The interrupt the thread takes ahead of the instruction at `pc`,
    /// or `None`.
    ///
    /// The external and decrementer exceptions wait while MSR\[EE\] = 0.
    /// A move of the MSR ends the batch. After a move that sets EE, the
    /// thread takes a waiting exception ahead of the first instruction of
    /// the next batch.
    ///
    /// The thread takes the exceptions in this order:
    /// 1. a direct external exception;
    /// 2. a mediated external exception, which also waits while the
    ///    thread is in hypervisor state with MSR\[PR\] = 0;
    /// 3. a decrementer exception.
    ///
    /// A direct exception is an entry of the vector that CellGov's
    /// hypervisor already made. A mediated exception that exists at the
    /// same time came after that entry, so the thread takes the direct
    /// one first.
    ///
    /// A thread that waits for the decrementer does not wake at its
    /// deadline: CellGov's hypervisor owns that wait.
    ///
    /// [PPC-Book3 p:81 s:6.3] A decrementer exception exists while DEC bit 0 is 1.
    ///
    /// Facts: `topic:hw.ppu_interrupt.interrupt_priority`.
    pub(super) fn boundary_interrupt(
        &mut self,
        ctx: &ExecutionContext<'_>,
        entry: &BatchEntry,
        pc: u64,
    ) -> Option<BoundaryInterrupt> {
        let sup = self.state.supervisor()?;
        if sup.msr & MSR_EE == 0 {
            return None;
        }
        if let Some(raiser) = sup.external {
            return Some(BoundaryInterrupt::External(raiser));
        }
        if sup.mediated && mediated_enabled(sup.msr) {
            return Some(BoundaryInterrupt::Mediated);
        }
        let tb = self.boundary_time_base(ctx, entry, pc);
        // The test reads the time base, so the step publishes a clock read.
        self.state.tb = tb;
        self.state.clock_read = true;
        let dec = self.state.supervisor()?.dec_at(tb);
        ((dec as i32) < 0).then_some(BoundaryInterrupt::Decrementer)
    }

    /// Takes `interrupt` ahead of the instruction at `pc`, and yields at
    /// the interrupt boundary. The instructions the batch retired commit.
    ///
    /// A mediated external interrupt enters the hypervisor, which decides
    /// where the thread goes. So its take leaves the thread at `pc`; see
    /// [`Self::enter_mediated_external_vector`] and
    /// [`Self::resume_from_mediated_take`].
    pub(super) fn boundary_interrupt_yield(
        &mut self,
        entry: &BatchEntry,
        effects: &mut Vec<Effect>,
        pc: u64,
        interrupt: BoundaryInterrupt,
    ) -> ExecutionStepResult {
        self.note_entry_context_sync(entry);
        if interrupt != BoundaryInterrupt::Mediated {
            return self.boundary_yield(entry, effects, pc, interrupt.record(pc));
        }
        self.close_block(effects);
        let mut record = interrupt.record(pc);
        let Some(msr) = self.state.supervisor().map(|s| s.msr) else {
            // `boundary_interrupt` finds no interrupt for a thread with no
            // supervisor registers.
            debug_assert!(
                false,
                "a mediated take on a thread with no supervisor registers"
            );
            return self.boundary_result(entry, pc, record);
        };
        record.srr1 = entry_srr1(msr, record.srr1);
        self.state.pc = pc;
        self.boundary_result(entry, pc, record)
    }

    /// Moves the thread from the interrupted instruction to the external
    /// vector, as lv1's vector entry does after a mediated take. Returns
    /// `false`, and changes nothing, when the thread has no supervisor
    /// registers.
    ///
    /// The method reads the interrupted instruction from the thread's pc,
    /// and the MSR at the take from the thread's MSR. So the caller calls
    /// it once, after the take and before the thread runs again.
    #[must_use]
    pub fn enter_mediated_external_vector(&mut self) -> bool {
        if self.state.supervisor().is_none() {
            return false;
        }
        let pc = self.state.pc;
        self.enter_interrupt(BoundaryInterrupt::Mediated.record(pc));
        true
    }

    /// Returns the thread to the interrupted instruction, as lv1's `hrfid`
    /// does when its handler enters no vector after a mediated take.
    /// Returns `false`, and changes nothing, when the thread has no
    /// supervisor registers.
    ///
    /// The thread keeps its pc, SRR0 and SRR1, and takes the MSR that
    /// `hrfid` gives for the take's SRR1.
    ///
    /// Facts: `topic:hw.ppu_interrupt.mediated_external_interrupt`.
    #[must_use]
    pub fn resume_from_mediated_take(&mut self) -> bool {
        self.state
            .update_supervisor(|s| {
                s.msr = hrfid_msr(entry_srr1(s.msr, SRR1_MEDIATED_EXTERNAL), s.msr);
            })
            .is_some()
    }

    /// Takes the trace interrupt of the instruction at `pc`, and yields at
    /// the interrupt boundary.
    ///
    /// The interrupt sets SRR0 to `srr0`. The instruction and the
    /// instructions the batch retired before it commit. The thread takes
    /// the trace interrupt ahead of an external or decrementer interrupt.
    ///
    /// Facts: `topic:hw.ppu_interrupt.interrupt_priority`.
    pub(super) fn trace_yield(
        &mut self,
        entry: &BatchEntry,
        effects: &mut Vec<Effect>,
        pc: u64,
        srr0: u64,
    ) -> ExecutionStepResult {
        self.note_entry_context_sync(entry);
        let record = InterruptRecord {
            vector: VECTOR_TRACE,
            srr0,
            srr1: SRR1_TRACE,
            dsisr: None,
            dar: None,
        };
        self.boundary_yield(entry, effects, pc, record)
    }

    /// Records the context synchronization of interrupt entry, when the
    /// batch records code events. The `sc` of a system call interrupt
    /// records its own.
    ///
    /// [PPC-Book3 p:61 s:5.2] Every interrupt except system reset and machine check is context synchronizing.
    fn note_entry_context_sync(&mut self, entry: &BatchEntry) {
        if entry.trace {
            self.code_events.push(CodeEvent::ContextSync);
        }
    }

    /// The time base that an `mftb` at `pc` reads.
    fn boundary_time_base(&self, ctx: &ExecutionContext<'_>, entry: &BatchEntry, pc: u64) -> u64 {
        let (ops, _) = crate::timing::classify(&PpuInstruction::Mftb { rt: 0 }, &self.state);
        self.time_base_at_issue(ctx, entry, pc, &ops[0])
    }

    /// Sets the interrupt registers from `record`, whose `srr1` holds
    /// the cause bits only, and moves the thread to the vector. Returns
    /// the record with the whole SRR1.
    fn enter_interrupt(&mut self, mut record: InterruptRecord) -> InterruptRecord {
        let Some(msr) = self.state.supervisor().map(|s| s.msr) else {
            debug_assert!(
                false,
                "interrupt entry on a thread with no supervisor registers"
            );
            return record;
        };
        record.srr1 = entry_srr1(msr, record.srr1);
        self.state.update_supervisor(|s| {
            s.srr0 = record.srr0;
            s.srr1 = record.srr1;
            if let Some(dar) = record.dar {
                s.dar = dar;
            }
            if let Some(dsisr) = record.dsisr {
                s.dsisr = dsisr;
            }
            s.msr = if record.vector == VECTOR_EXTERNAL {
                external_interrupt_msr(msr)
            } else {
                entry_msr(msr)
            };
        });
        // With IR = 0 the fetch at the vector goes through the real mode
        // offset.
        self.state.pc = record.vector;
        record
    }

    /// Publishes the block, takes the interrupt `record` names, and
    /// yields at the interrupt boundary with the whole interrupt record.
    fn boundary_yield(
        &mut self,
        entry: &BatchEntry,
        effects: &mut Vec<Effect>,
        pc: u64,
        record: InterruptRecord,
    ) -> ExecutionStepResult {
        self.close_block(effects);
        let record = self.enter_interrupt(record);
        self.boundary_result(entry, pc, record)
    }

    /// The step result of an interrupt boundary at `pc`, whose record
    /// holds the whole SRR1.
    fn boundary_result(
        &self,
        entry: &BatchEntry,
        pc: u64,
        record: InterruptRecord,
    ) -> ExecutionStepResult {
        ExecutionStepResult {
            yield_reason: YieldReason::InterruptBoundary,
            consumed_cost: self.cost(entry),
            local_diagnostics: LocalDiagnostics {
                pc: Some(pc),
                lr: Some(self.state.lr()),
                syscall_lev: None,
                faulting_ea: None,
                faulting_ra: None,
                fault_regs: None,
                data_access: None,
                interrupt: Some(record),
                mfc_refusal: None,
                unmodelled_state: None,
                problem_state_entry: None,
            },
            fault: None,
            syscall_args: None,
        }
    }

    /// Raises an external exception for the thread. Returns `false`, and
    /// changes nothing, when the thread has no supervisor registers.
    ///
    /// The exception exists until [`Self::clear_external_exception`].
    #[must_use]
    pub fn raise_external_exception(&mut self, raiser: ExternalRaiser) -> bool {
        self.state
            .update_supervisor(|s| s.external = Some(raiser))
            .is_some()
    }

    /// Clears the thread's external exception. Returns `false`, and
    /// changes nothing, when the thread has no supervisor registers.
    #[must_use]
    pub fn clear_external_exception(&mut self) -> bool {
        self.state
            .update_supervisor(|s| s.external = None)
            .is_some()
    }

    /// Raises a mediated external exception for the thread, as the
    /// hypervisor's LPCR\[MER\] = 1 does. Returns `false`, and changes
    /// nothing, when the thread has no supervisor registers.
    ///
    /// The exception exists until
    /// [`Self::clear_mediated_external_exception`].
    #[must_use]
    pub fn raise_mediated_external_exception(&mut self) -> bool {
        self.state
            .update_supervisor(|s| s.mediated = true)
            .is_some()
    }

    /// Clears the thread's mediated external exception, as the
    /// hypervisor's LPCR\[MER\] = 0 does. Returns `false`, and changes
    /// nothing, when the thread has no supervisor registers.
    #[must_use]
    pub fn clear_mediated_external_exception(&mut self) -> bool {
        self.state
            .update_supervisor(|s| s.mediated = false)
            .is_some()
    }
}

#[cfg(test)]
#[path = "tests/interrupt/interrupt_entry_tests.rs"]
mod interrupt_entry_tests;

#[cfg(test)]
#[path = "tests/interrupt/interrupt_support.rs"]
mod interrupt_support;

#[cfg(test)]
#[path = "tests/interrupt/interrupt_class_tests.rs"]
mod interrupt_class_tests;

#[cfg(test)]
#[path = "tests/interrupt/interrupt_bp_vr_tests.rs"]
mod interrupt_bp_vr_tests;

#[cfg(test)]
#[path = "tests/interrupt/interrupt_hypervisor_spr_tests.rs"]
mod interrupt_hypervisor_spr_tests;

#[cfg(test)]
#[path = "tests/interrupt/interrupt_batch_tests.rs"]
mod interrupt_batch_tests;

#[cfg(test)]
#[path = "tests/interrupt/interrupt_kept_loads_tests.rs"]
mod interrupt_kept_loads_tests;

#[cfg(test)]
#[path = "tests/interrupt/interrupt_boundary_tests.rs"]
mod interrupt_boundary_tests;

#[cfg(test)]
#[path = "tests/interrupt/interrupt_mediated_tests.rs"]
mod interrupt_mediated_tests;

#[cfg(test)]
#[path = "tests/interrupt/interrupt_mediated_resume_tests.rs"]
mod interrupt_mediated_resume_tests;

#[cfg(test)]
#[path = "tests/interrupt/interrupt_system_call_tests.rs"]
mod interrupt_system_call_tests;

#[cfg(test)]
#[path = "tests/problem_state_entry_tests.rs"]
mod problem_state_entry_tests;

#[cfg(test)]
#[path = "tests/interrupt/interrupt_code_event_tests.rs"]
mod interrupt_code_event_tests;

#[cfg(test)]
#[path = "tests/hypercall_yield_tests.rs"]
mod hypercall_yield_tests;

#[cfg(test)]
#[path = "tests/hypercall_return_tests.rs"]
mod hypercall_return_tests;

#[cfg(test)]
#[path = "tests/hypercall_sc_save_restore_tests.rs"]
mod hypercall_sc_save_restore_tests;

#[cfg(test)]
#[path = "tests/boundary_registers_tests.rs"]
mod boundary_registers_tests;

#[cfg(test)]
#[path = "tests/decrementer_zero_tests.rs"]
mod decrementer_zero_tests;

#[cfg(test)]
#[path = "tests/decrementer_write_tests.rs"]
mod decrementer_write_tests;

#[cfg(test)]
#[path = "tests/boundary_time_base_tests.rs"]
mod boundary_time_base_tests;

#[cfg(test)]
#[path = "tests/interrupt/interrupt_facility_tests.rs"]
mod interrupt_facility_tests;

#[cfg(test)]
#[path = "tests/interrupt/interrupt_trace_tests.rs"]
mod interrupt_trace_tests;

#[cfg(test)]
#[path = "tests/interrupt/interrupt_endian_tests.rs"]
mod interrupt_endian_tests;
