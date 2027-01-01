//! Fault diagnostics and the rollback of a batch that faults with
//! nothing retired.

use super::batch::BatchEntry;
use super::ppu_unit::PpuExecutionUnit;
use crate::exec::PpuFault;
use cellgov_effects::{Effect, FaultKind};
use cellgov_exec::{
    ExecutionStepResult, FaultRegisterDump, LocalDiagnostics, UnitStatus, YieldReason,
};
use cellgov_time::InstructionCost;

impl PpuExecutionUnit {
    fn capture_regs(&self) -> FaultRegisterDump {
        FaultRegisterDump {
            gprs: *self.state.gpr.as_array(),
            lr: self.state.lr(),
            ctr: self.state.ctr(),
            xer: self.state.xer(),
            cr: self.state.cr(),
        }
    }

    /// The diagnostics of `fault` at `pc`, with the registers at that
    /// point and, for a PPE interrupt, the interrupt registers.
    pub(super) fn fault_diag(&self, pc: u64, fault: &PpuFault) -> LocalDiagnostics {
        let mut diag = LocalDiagnostics {
            pc: Some(pc),
            lr: Some(self.state.lr()),
            syscall_lev: None,
            faulting_ea: None,
            faulting_ra: None,
            fault_regs: Some(self.capture_regs()),
            data_access: None,
            interrupt: None,
            mfc_refusal: None,
            unmodelled_state: None,
            problem_state_entry: None,
        };
        fault.annotate(pc, &mut diag);
        diag
    }

    /// Fault-discards-all: [`Self::rewind_to_fault`], then mark the unit
    /// faulted.
    fn discard_batch(&mut self, entry: &BatchEntry, effects: &mut Vec<Effect>, keep: bool) {
        self.rewind_to_fault(entry, effects, keep);
        self.status = UnitStatus::Faulted;
    }

    /// [`Self::rewind_batch`] for a batch whose first instruction faults.
    ///
    /// With `keep`, the faulting instruction keeps the GPRs that it wrote
    /// and the reads that it published. The result is then the same at
    /// every budget: a batch with a budget of 1 takes no snapshot to
    /// restore.
    pub(super) fn rewind_to_fault(
        &mut self,
        entry: &BatchEntry,
        effects: &mut Vec<Effect>,
        keep: bool,
    ) {
        if !keep {
            return self.rewind_batch(entry, effects);
        }
        debug_assert_eq!(
            self.retirement_counter, entry.retired,
            "a retired instruction would keep its registers"
        );
        let gprs = *self.state.gpr.as_array();
        let reads: Vec<Effect> = effects
            .iter()
            .filter(|e| matches!(e, Effect::SharedReadIntent { .. }))
            .cloned()
            .collect();
        self.rewind_batch(entry, effects);
        for (r, value) in gprs.into_iter().enumerate() {
            self.state.set_gpr(r, value);
        }
        effects.extend(reads);
    }

    /// Restore the batch-entry state, drop staged stores, fetch runs and
    /// effects, and rewind the per-step trace to the batch entry.
    ///
    /// The rollback keeps the page table reads and the R and C writes of
    /// the batch's table searches. A search reads and writes the table
    /// even when its access takes an interrupt. The caches and the branch
    /// predictor keep the changes of the discarded instructions.
    pub(super) fn rewind_batch(&mut self, entry: &BatchEntry, effects: &mut Vec<Effect>) {
        if let Some(snap) = entry.snapshot.as_ref() {
            self.state = snap.clone();
        }
        if let Some(core) = entry.timing {
            self.timing.restore(core);
        }
        self.store_buf.clear();
        self.drop_fetch_runs();
        effects.clear();
        self.per_step_hashes.truncate(entry.hashes);
        self.per_step_full_states.truncate(entry.fulls);
        self.barriers.truncate(entry.barriers);
        self.code_events.truncate(entry.code_events);
        self.retirement_counter = entry.retired;
    }

    /// Roll the batch back and yield `fault` at `pc`, with the
    /// diagnostics of the fault site's registers before the rollback.
    /// `keep` is as [`Self::rewind_to_fault`] takes it.
    pub(super) fn fault_yield(
        &mut self,
        entry: &BatchEntry,
        effects: &mut Vec<Effect>,
        pc: u64,
        fault: &PpuFault,
        keep: bool,
    ) -> ExecutionStepResult {
        let diag = self.fault_diag(pc, fault);
        self.discard_batch(entry, effects, keep);
        ExecutionStepResult {
            yield_reason: YieldReason::Fault,
            consumed_cost: InstructionCost::ZERO,
            local_diagnostics: diag,
            fault: Some(FaultKind::Guest(fault.guest_code())),
            syscall_args: None,
        }
    }
}
