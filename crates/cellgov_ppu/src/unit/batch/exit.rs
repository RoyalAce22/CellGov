//! The fault exits of a batch:
//! - the attempt of an instruction and the counts its rollback returns to;
//! - how an instruction faulted and what the loop does next;
//! - the rollback of a faulted attempt;
//! - the yield at the fault.

use super::miss::MissStep;
use super::regions::RegionTable;
use super::run::BatchEntry;
use crate::exec::{loads_gprs_before_fault, note_unit_use_at_fault, PpuFault, PpuInterrupt};
use crate::instruction;
use crate::unit::ppu_unit::PpuExecutionUnit;
use cellgov_effects::Effect;
use cellgov_exec::ExecutionStepResult;

#[cfg(test)]
#[path = "tests/faulted_load_provisional_tests.rs"]
mod faulted_load_provisional_tests;

/// How an instruction faulted.
pub(in crate::unit) enum FaultExit {
    /// A fault the fetch, the decode or the instruction reported.
    Verdict(PpuFault),
    /// A memory fault the instruction reported, and whether its access
    /// was a store.
    Mem(cellgov_mem::MemError, bool),
}

/// One run of an instruction, and the counts its rollback returns to.
pub(super) struct Attempt {
    /// The instruction, or the fused pair, that the attempt runs.
    pub(super) insn: instruction::PpuInstruction,
    pub(super) step_pc: u64,
    /// Whether `insn` is a fused pair.
    pub(super) pair: bool,
    pub(super) effects_before: usize,
    pub(super) stores_before: usize,
    /// The provisional read count before the attempt.
    pub(super) reads_before: u64,
    /// The `lwarx` and `ldarx` execution counts before the attempt;
    /// `None` when the thread does not translate.
    pub(super) witnesses: Option<(u64, u64)>,
    /// The unit's table write and read counts before the first attempt
    /// of the instruction. A rerun after a translation miss keeps them.
    pub(super) searches_before: (usize, usize),
    /// The GPRs before a load multiple or load string, which can write
    /// some of them and then fault; `None` for every other instruction.
    pub(super) gprs_before: Option<Box<[u64; 32]>>,
}

/// Where a batch stops at an instruction that faulted.
pub(super) struct FaultSite {
    pub(super) step_pc: u64,
    /// The pc of the last instruction the batch retired.
    pub(super) last_retired: u64,
    /// The effect and buffered store counts before the instruction.
    pub(super) boundary: (usize, usize),
    /// Whether the instruction keeps the GPRs that it wrote before its
    /// fault.
    pub(super) keeps_gprs: bool,
    /// The instruction, or `None` for a fault ahead of its dispatch.
    pub(super) insn: Option<instruction::PpuInstruction>,
}

impl Attempt {
    /// The effect, buffered store and provisional read counts before the
    /// attempt.
    #[inline(always)]
    pub(super) fn marks(&self) -> (usize, usize, u64) {
        (self.effects_before, self.stores_before, self.reads_before)
    }
}

/// What the batch loop does with an attempt that faulted.
pub(super) enum Retry {
    /// The instruction runs again against the rebuilt views.
    Rerun,
    /// The fused pair runs again split.
    Split,
    /// The batch ends before the instruction, which the next batch runs
    /// again.
    EndBatch,
    /// The batch ends at this fault.
    Stop(FaultExit),
}

impl PpuExecutionUnit {
    /// Records the counts an attempt of `insn` at `step_pc` rolls back to.
    ///
    /// `rerun` holds the table write and read counts before the first
    /// attempt, when this attempt runs `insn` again after a translation
    /// miss.
    #[inline(always)]
    pub(super) fn begin_attempt(
        &self,
        mem: &cellgov_mem::GuestMemory,
        effects_len: usize,
        insn: instruction::PpuInstruction,
        step_pc: u64,
        translating: bool,
        rerun: Option<(usize, usize)>,
    ) -> Attempt {
        let pair = insn.is_super_pair();
        let stores_before = self.store_buf.len();
        // A pair that refuses runs again split, and
        // `undo_fused_attempt` takes back its reads. An instruction
        // that runs again after a translation miss, or in the next batch
        // after a fault, takes back its reads the same way.
        let reads_before = mem.provisional_read_count();
        // An `lwarx` or `ldarx` counts its execution before its access,
        // so an attempt that misses in the translation cache or faults
        // gives its count back before the instruction runs again.
        let witnesses =
            translating.then_some((self.state.lwarx_executed, self.state.ldarx_executed));
        let gprs_before =
            loads_gprs_before_fault(&insn).then(|| Box::new(*self.state.gpr.as_array()));
        Attempt {
            insn,
            step_pc,
            pair,
            effects_before: effects_len,
            stores_before,
            reads_before,
            witnesses,
            searches_before: rerun.unwrap_or((self.table_writes.len(), self.table_reads.len())),
            gprs_before,
        }
    }

    /// Takes back the GPRs that `attempt` loaded ahead of its fault and the
    /// provisional reads that it logged, when the batch commits the
    /// instructions before it. The next batch runs the instruction again,
    /// and loads and logs them there.
    pub(super) fn undo_loads_ahead_of_commit(
        &mut self,
        mem: &cellgov_mem::GuestMemory,
        entry: &BatchEntry,
        attempt: &Attempt,
    ) {
        if self.retirement_counter == entry.retired {
            return;
        }
        mem.rewind_provisional_reads(attempt.reads_before);
        self.restore_loaded_gprs(attempt);
    }

    /// Takes back the GPRs that `attempt` loaded before its fault or its
    /// translation miss, because the instruction runs again.
    pub(super) fn restore_loaded_gprs(&mut self, attempt: &Attempt) {
        if let Some(gprs) = &attempt.gprs_before {
            self.state.set_gpr_all(**gprs);
        }
    }

    /// The [`Retry`] for `attempt`, which faulted with `exit`.
    #[inline]
    pub(super) fn settle_fault<'m>(
        &mut self,
        mem: &'m cellgov_mem::GuestMemory,
        effects: &mut Vec<Effect>,
        regions: &mut RegionTable<'m>,
        translating: bool,
        attempt: &Attempt,
        exit: FaultExit,
    ) -> Retry {
        let exit = match self.miss_step(mem, effects, regions, translating, attempt, exit) {
            MissStep::Stop(exit) => exit,
            MissStep::EndBatch => return Retry::EndBatch,
            MissStep::Rerun => return Retry::Rerun,
        };
        // The instruction did not retire, and it runs again: in the
        // next batch, or after the kernel's handler returns. So its
        // `lwarx` or `ldarx` count goes back, as after a miss.
        // [PPC-Book3 p:62 s:5.3.1] Depending on the interrupt type, the instruction that causes a precise interrupt may appear not to have begun execution.
        self.restore_witnesses(attempt.witnesses);
        if attempt.pair {
            self.undo_fused_attempt(mem, effects, attempt.marks(), attempt.step_pc);
            return Retry::Split;
        }
        Retry::Stop(exit)
    }

    /// Drops what a fused pair at `step_pc` staged before its second half
    /// refused, so the pair can run again split.
    ///
    /// It takes back the provisional reads the pair logged, down to the
    /// count `reads`, so the split run logs each of its reads once.
    ///
    /// The first half may apply before the second refuses, and its rerun
    /// alone leaves the same state. A first half that writes a register it
    /// reads is one of these:
    /// - a load (`lwz rT,d(rT)`), which refuses before it writes;
    /// - the `or` of `or; lwz` (`or rA,rA,rB`).
    ///
    /// These fused pairs write no register until every load passes:
    /// `ldu; ldu`, `lwz; lwz`, `lbz; lbz`, `or; lwz`, and `ld; ld` outside
    /// the same-base pair.
    pub(super) fn undo_fused_attempt(
        &mut self,
        mem: &cellgov_mem::GuestMemory,
        effects: &mut Vec<Effect>,
        (effects_len, stores_len, reads): (usize, usize, u64),
        step_pc: u64,
    ) {
        effects.truncate(effects_len);
        self.store_buf.truncate(stores_len);
        mem.rewind_provisional_reads(reads);
        self.hand_back_break_skip(step_pc);
    }

    /// Restores the `lwarx` and `ldarx` execution counts to their values before the attempt.
    ///
    /// After a translation miss, only the successful retry counts. An attempt that ends in a fault does not count.
    pub(super) fn restore_witnesses(&mut self, witnesses: Option<(u64, u64)>) {
        if let Some((lwarx, ldarx)) = witnesses {
            self.state.lwarx_executed = lwarx;
            self.state.ldarx_executed = ldarx;
        }
    }

    /// Ends the batch at the instruction at `site`, which faulted.
    ///
    /// When an earlier instruction of the batch retired, the batch ends
    /// as an exhausted budget does:
    /// - the retired instructions commit;
    /// - the unit drops the effects and the staged stores past the site's
    ///   boundary;
    /// - PC stays on the faulting instruction.
    ///
    /// The next batch runs that instruction with no retired instruction
    /// ahead of it. Its fault then discards no instruction that completed
    /// before it [PPC-Book3 p:61 s:5.2].
    ///
    /// When no instruction of the batch retired, the thread ends at the
    /// fault, or takes its interrupt at the kernel's vector
    /// ([`Self::delivered_interrupt`]).
    pub(super) fn end_at_fault(
        &mut self,
        entry: &BatchEntry,
        effects: &mut Vec<Effect>,
        site: &FaultSite,
        exit: FaultExit,
    ) -> ExecutionStepResult {
        if self.retirement_counter > entry.retired {
            effects.truncate(site.boundary.0);
            self.store_buf.truncate(site.boundary.1);
            self.hand_back_break_skip(site.step_pc);
            return self.budget_yield(entry, effects, site.last_retired);
        }
        match exit {
            FaultExit::Verdict(f) => self.stop_at_fault(entry, effects, site, &f),
            FaultExit::Mem(e, store) => self.mem_fault_yield(entry, effects, site, e, store),
        }
    }

    /// Takes the interrupt of `fault` at the kernel's vector, or yields the
    /// fault that ends the thread.
    fn stop_at_fault(
        &mut self,
        entry: &BatchEntry,
        effects: &mut Vec<Effect>,
        site: &FaultSite,
        fault: &PpuFault,
    ) -> ExecutionStepResult {
        let (pc, keep) = (site.step_pc, site.keeps_gprs);
        match self.delivered_interrupt(fault) {
            Some(interrupt) => self.interrupt_yield(entry, effects, pc, &interrupt, keep),
            None => {
                let stop = self.fault_yield(entry, effects, pc, fault, keep);
                if let Some(insn) = &site.insn {
                    note_unit_use_at_fault(insn, fault, &mut self.state);
                }
                stop
            }
        }
    }

    /// Yields the data storage interrupt for the memory fault an
    /// instruction reported, or takes it at the kernel's vector, then
    /// counts it.
    #[inline]
    fn mem_fault_yield(
        &mut self,
        entry: &BatchEntry,
        effects: &mut Vec<Effect>,
        site: &FaultSite,
        e: cellgov_mem::MemError,
        store: bool,
    ) -> ExecutionStepResult {
        let (refused_by, unmapped) = match &e {
            cellgov_mem::MemError::Unmapped(_) => (None, true),
            cellgov_mem::MemError::ReservedWrite { region, .. } => (Some(*region), false),
            _ => (None, false),
        };
        let fault = match PpuInterrupt::data_storage(&e, store) {
            Some(interrupt) => PpuFault::Interrupt(interrupt),
            None => {
                // A load or store refusal is `Unmapped` or `ReservedWrite`.
                debug_assert!(false, "a memory fault carrying {e:?}");
                PpuFault::Internal("memory fault without an address")
            }
        };
        let mut result = self.stop_at_fault(entry, effects, site, &fault);
        // Only the terminal fault's diagnostics carry the data access.
        if let Some(access) = result.local_diagnostics.data_access.as_mut() {
            access.refused_by = refused_by;
        }
        // The counts go up after the rollback, so the restore of the
        // entry snapshot keeps the record of this fault. The state hash
        // excludes them.
        self.state.mem_fault_arm_entries = self.state.mem_fault_arm_entries.wrapping_add(1);
        if unmapped {
            self.state.mem_fault_unmapped_routed =
                self.state.mem_fault_unmapped_routed.wrapping_add(1);
        }
        result
    }
}
