//! Runtime constructors.

use cellgov_dma::{DmaQueue, FixedLatency};
use cellgov_lv2::Lv2Host;
use cellgov_mem::GuestMemory;
use cellgov_sync::{MailboxRegistry, SignalRegistry};
use cellgov_time::{Budget, Epoch, GuestTicks};
use cellgov_trace::TraceWriter;

use crate::commit::CommitPipeline;
use crate::registry::UnitRegistry;
use crate::scheduler::LowestClockScheduler;
use crate::syscall_table::SyscallResponseTable;

use super::{Runtime, RuntimeMode};

/// Default DMA completion latency in guest ticks under the
/// workspace [`FixedLatency`] model. Folds into per-tag completion
/// timing and the cross-runner parity verdict.
///
/// 32 ticks is 10 ns rounded up to a whole tick.
///
/// The value is not a measurement. A title's boot installs
/// [`cellgov_dma::MeasuredMfcLatency`] through
/// [`Runtime::use_measured_dma_latency`], which charges a transfer an MFC
/// command issued the time the `spu_dma_timing` console capture measured
/// and keeps this value for any other transfer.
pub const DEFAULT_DMA_LATENCY_TICKS: GuestTicks = GuestTicks::new(32);

impl Runtime {
    /// Charge each MFC transfer the time the console measures for its
    /// direction and size, from the next transfer enqueued on. A transfer
    /// no MFC command issued keeps [`DEFAULT_DMA_LATENCY_TICKS`].
    pub fn use_measured_dma_latency(&mut self) {
        self.dma_latency = Box::new(cellgov_dma::MeasuredMfcLatency::new(
            DEFAULT_DMA_LATENCY_TICKS.raw(),
        ));
    }

    /// Construct a runtime with a default [`TraceWriter`].
    ///
    /// # Non-obvious defaults
    ///
    /// - DMA latency: a fixed default via [`FixedLatency`].
    /// - Scheduler: [`LowestClockScheduler`], over each unit's own clock.
    /// - Runtime mode: [`RuntimeMode::FullTrace`]; the trivial-step
    ///   fast path is `FaultDriven`-only.
    /// - NV method roster:
    ///   [`crate::rsx::method::NvMethodTable::with_default_handlers`].
    ///
    /// # Zero values
    ///
    /// `max_steps == 0` makes the first [`Runtime::step`] return
    /// `Err(StepError::MaxStepsExceeded)`. `Budget::ZERO` stalls
    /// without retiring work.
    pub fn new(memory: GuestMemory, budget_per_step: Budget, max_steps: usize) -> Self {
        Self::with_trace_writer(memory, budget_per_step, max_steps, TraceWriter::new())
    }

    /// Like [`Runtime::new`] but takes a caller-supplied
    /// [`TraceWriter`]. The zoom trace inherits the main trace's
    /// level filter via [`TraceWriter::clone`].
    pub fn with_trace_writer(
        memory: GuestMemory,
        budget_per_step: Budget,
        max_steps: usize,
        trace: TraceWriter,
    ) -> Self {
        let zoom_trace = {
            let mut t = trace.clone();
            t.clear();
            t
        };
        Self {
            registry: UnitRegistry::new(),
            mailbox_registry: MailboxRegistry::new(),
            signal_registry: SignalRegistry::new(),
            reservations: cellgov_sync::ReservationTable::new(),
            rsx_cursor: crate::rsx::RsxFifoCursor::new(),
            rsx_sem_offsets: crate::rsx::RsxSemaphoreOffsets::default(),
            rsx_mirror_writes: false,
            rsx_window_access: cellgov_mem::RegionAccess::ReadWrite,
            rsx_flip: crate::rsx::flip::RsxFlipState::new(),
            rsx_methods: crate::rsx::method::NvMethodTable::with_default_handlers(),
            dma_queue: DmaQueue::new(),
            timer_wakes: crate::timer_queue::TimerWakeQueue::new(),
            dma_latency: Box::new(FixedLatency::new(DEFAULT_DMA_LATENCY_TICKS.raw())),
            runnable_buf: Vec::new(),
            observations: crate::runtime::StepObservations::default(),
            calls: Default::default(),
            pending_commit: None,
            step_serial: 0,
            spu_thread_failure: None,
            mfc_exception: None,
            lv2_host: Lv2Host::new(),
            hypervisor: cellgov_lv1::Hypervisor::new(),
            held_inputs: Default::default(),
            input_ahead: false,
            spu_areas: Default::default(),
            gpu: Default::default(),
            unsettled_host_write: None,
            syscall_responses: SyscallResponseTable::new(),
            spu_factory: None,
            ppu_factory: None,
            process_spawn_loader: None,
            pending_child_inits: Vec::new(),
            scheduler: Box::new(LowestClockScheduler::new()),
            commit_pipeline: CommitPipeline::new(),
            memory,
            spaces: Default::default(),
            time: GuestTicks::ZERO,
            time_base: 0,
            epoch: Epoch::ZERO,
            budget_per_step,
            steps_taken: 0,
            max_steps,
            trace,
            last_scheduled_unit: None,
            step_woke_others: false,
            ppe_placement: Default::default(),
            effects_buf: Vec::new(),
            rsx_label_base: 0,
            mode: RuntimeMode::FullTrace,
            trivial_commit_fast_path: true,
            per_step_index: 0,
            zoom_trace,
            scheduler_dirty_after_restore: false,
            rsx_label_writes_committed: 0,
            rsx_set_reference_dispatches: 0,
            timer_sleep_dispatches: 0,
            rsx_call_stack: crate::rsx::RsxCallStack::new(),
            rsx_consume_fifo: false,
            lv2_direct_committed_writes: 0,
            code_writes: Default::default(),
            code_coherence: Default::default(),
            tap: None,
        }
    }
}

#[cfg(test)]
#[path = "tests/construction_tests.rs"]
mod tests;
