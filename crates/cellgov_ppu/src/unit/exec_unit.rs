//! The [`ExecutionUnit`] contract the runtime drives the PPU through.

use super::batch::NoTap;
use super::ppu_unit::{PpuExecutionUnit, PpuSnapshot};
use crate::mmu::Partition;
use crate::observation::PpuArchitecturalState;
use crate::supervisor::DataBreakpoint;
use cellgov_effects::Effect;
use cellgov_event::UnitId;
use cellgov_exec::{
    BoundaryRegisters, ExecutionContext, ExecutionStepResult, ExecutionUnit, ExternalRaiser,
    SaveRestore, UnitStatus,
};
use cellgov_time::{Budget, GuestTicks};

impl ExecutionUnit for PpuExecutionUnit {
    type Snapshot = PpuSnapshot;

    fn unit_id(&self) -> UnitId {
        self.id
    }

    fn status(&self) -> UnitStatus {
        self.status
    }

    fn run_until_yield(
        &mut self,
        budget: Budget,
        ctx: &ExecutionContext<'_>,
        effects: &mut Vec<Effect>,
    ) -> ExecutionStepResult {
        let mut result = match self.tap.take() {
            None => self.run_batch(budget, ctx, effects, &NoTap),
            Some(tap) => {
                let result = self.run_batch(budget, ctx, effects, tap.as_ref());
                self.tap = Some(tap);
                result
            }
        };
        result.local_diagnostics.problem_state_entry = self.state.problem_state_entry.take();
        // The runtime reads the state hash only between batches. One
        // check here costs the same at any batch length. A PPU tap that
        // reads the hash at dispatch reads it inside the batch, and only
        // this check covers it: the check does not catch an accumulator
        // that goes out of date and comes back inside one batch.
        debug_assert!(
            self.state.hash_is_current(),
            "state-hash accumulator out of date at the batch exit, pc 0x{:x}",
            self.state.pc
        );
        result
    }

    fn snapshot(&self) -> PpuSnapshot {
        // Every field is named, so a new one fails to compile here until
        // the snapshot takes it or says why not.
        let PpuExecutionUnit {
            // The unit's identity, which a restore keeps.
            id: _,
            state,
            status,
            break_pc,
            break_skip,
            // Trace output the runtime drains.
            per_step_hashes: _,
            per_step_full_states: _,
            barriers: _,
            code_events: _,
            // Trace instruments: the step the records carry and the
            // window of full records.
            retirement_counter: _,
            full_state_window: _,
            // A cache of guest memory that `invalidate_code` keeps current.
            instruction_shadow: _,
            shadow_hits: _,
            shadow_misses: _,
            // Batch-local: each batch entry clears them.
            fetch_start: _,
            fetch_last: _,
            fetch_runs: _,
            store_buf: _,
            table_reads: _,
            table_writes: _,
            device_access: _,
            // A cache of translations: a hit and a miss give one result.
            translations: _,
            timing,
            // Profile instruments and the observer.
            profile_mode: _,
            profile_insns: _,
            profile_pairs: _,
            profile_prev: _,
            operand_profile: _,
            load_profile: _,
            tap: _,
            // The thread's placement, which a restore keeps.
            fixed_ctrl: _,
        } = self;
        PpuSnapshot {
            state: PpuArchitecturalState::capture(state),
            status: *status,
            break_pc: *break_pc,
            break_skip: *break_skip,
            timing: timing.clone(),
        }
    }

    fn drain_retired_state_hashes(&mut self) -> Vec<(u64, u64)> {
        std::mem::take(&mut self.per_step_hashes)
    }

    fn drain_retired_state_full(&mut self) -> Vec<(u64, u64, cellgov_exec::PpuFingerprint)> {
        std::mem::take(&mut self.per_step_full_states)
    }

    fn drain_barriers(&mut self) -> Vec<cellgov_exec::RetiredBarrier> {
        std::mem::take(&mut self.barriers)
    }

    fn drain_code_events(&mut self) -> Vec<cellgov_exec::CodeEvent> {
        std::mem::take(&mut self.code_events)
    }

    fn drain_profile_insns(&mut self) -> Vec<(&'static str, u64)> {
        let map = std::mem::take(&mut self.profile_insns);
        let mut v: Vec<_> = map.into_iter().collect();
        v.sort_by_key(|e| std::cmp::Reverse(e.1));
        v
    }

    fn drain_profile_pairs(&mut self) -> Vec<((&'static str, &'static str), u64)> {
        let map = std::mem::take(&mut self.profile_pairs);
        let mut v: Vec<_> = map.into_iter().collect();
        v.sort_by_key(|e| std::cmp::Reverse(e.1));
        v
    }

    fn invalidate_code(&mut self, addr: u64, len: u64) {
        if let Some(s) = self.instruction_shadow.as_mut() {
            s.invalidate_range(addr, len);
        }
    }

    fn caches_code(&self) -> bool {
        self.instruction_shadow.is_some()
    }

    fn shares_ppe_issue(&self) -> bool {
        true
    }

    fn ppe_thread(&self) -> Option<u8> {
        Some(self.ctrl_thread())
    }

    fn in_problem_state(&self) -> bool {
        self.state.supervisor().is_none_or(|s| s.problem_state())
    }

    fn system_call_save_restore(&self) -> Option<SaveRestore> {
        Some(self.save_restore_at_sc())
    }

    fn boundary_registers(&self, tick: GuestTicks, time_base: u64) -> Option<BoundaryRegisters> {
        self.registers_at_boundary(tick, time_base)
    }

    fn decrementer_zero(&self, tick: GuestTicks, time_base: u64) -> Option<GuestTicks> {
        self.decrementer_zero_tick(tick, time_base)
    }

    fn write_decrementer(&mut self, value: u32, tick: GuestTicks, time_base: u64) -> bool {
        self.write_decrementer_at_boundary(value, tick, time_base)
    }

    fn load_page_table(&mut self, sdr1: u64, lb: u8) -> bool {
        self.state
            .update_supervisor(|s| {
                let p = &s.partition;
                match Partition::new(sdr1, p.rm_limit(), p.rm_offset(), lb) {
                    Ok(partition) => {
                        s.partition = partition;
                        true
                    }
                    Err(_) => false,
                }
            })
            .unwrap_or(false)
    }

    fn takes_page_table(&self) -> bool {
        self.state.supervisor().is_some()
    }

    fn set_data_breakpoint(&mut self, dabr: u64, dabrx: u64) -> bool {
        self.state
            .update_supervisor(|s| s.breakpoint = DataBreakpoint { dabr, dabrx })
            .is_some()
    }

    fn raise_external_exception(&mut self, raiser: ExternalRaiser) -> bool {
        PpuExecutionUnit::raise_external_exception(self, raiser)
    }

    fn holds_external_exception(&self) -> bool {
        self.state
            .supervisor()
            .is_some_and(|s| s.external.is_some())
    }

    fn clear_external_exception(&mut self) -> bool {
        PpuExecutionUnit::clear_external_exception(self)
    }

    fn raise_mediated_external_exception(&mut self) -> bool {
        PpuExecutionUnit::raise_mediated_external_exception(self)
    }

    fn clear_mediated_external_exception(&mut self) -> bool {
        PpuExecutionUnit::clear_mediated_external_exception(self)
    }

    fn enter_mediated_external_vector(&mut self) -> bool {
        PpuExecutionUnit::enter_mediated_external_vector(self)
    }

    fn resume_from_mediated_take(&mut self) -> bool {
        PpuExecutionUnit::resume_from_mediated_take(self)
    }

    fn time_base_read(&self) -> Option<u64> {
        self.state.clock_read.then_some(self.state.tb)
    }

    fn ppe_issue_pressure(&self) -> cellgov_exec::PpeIssuePressure {
        self.timing.pressure()
    }

    fn ppe_derat_source(&self) -> Option<cellgov_event::UnitId> {
        self.timing.derat_source()
    }

    fn shadow_stats(&self) -> (u64, u64) {
        (self.shadow_hits, self.shadow_misses)
    }

    fn register_dump(&self) -> Option<cellgov_exec::FaultRegisterDump> {
        Some(cellgov_exec::FaultRegisterDump {
            gprs: *self.state.gpr.as_array(),
            lr: self.state.lr(),
            ctr: self.state.ctr(),
            xer: self.state.xer(),
            cr: self.state.cr(),
        })
    }
}

#[cfg(test)]
#[path = "tests/load_page_table_tests.rs"]
mod load_page_table_tests;

#[cfg(test)]
#[path = "tests/takes_page_table_tests.rs"]
mod takes_page_table_tests;
