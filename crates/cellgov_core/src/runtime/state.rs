//! [`Runtime`] state struct -- the step-loop and commit-pipeline
//! owner. Per-method impls live in sibling submodules.

use cellgov_dma::{DmaLatencyModel, DmaQueue};
use cellgov_effects::Effect;
use cellgov_event::UnitId;
use cellgov_lv2::Lv2Host;
use cellgov_mem::GuestMemory;
use cellgov_sync::{MailboxRegistry, SignalRegistry};
use cellgov_time::{Budget, Epoch, GuestTicks};
use cellgov_trace::TraceWriter;

use crate::commit::CommitPipeline;
use crate::registry::UnitRegistry;
use crate::runtime::types::{PpuFactory, RuntimeMode, SpuFactory};
use crate::scheduler::Scheduler;
use crate::syscall_table::SyscallResponseTable;

/// Deterministic step-loop runtime over guest memory and registered units.
pub struct Runtime {
    pub(crate) registry: UnitRegistry,
    pub(super) mailbox_registry: MailboxRegistry,
    pub(super) signal_registry: SignalRegistry,
    pub(super) reservations: cellgov_sync::ReservationTable,
    pub(super) rsx_cursor: crate::rsx::RsxFifoCursor,
    /// Persists across commit boundaries: an OFFSET / RELEASE pair may
    /// straddle drains and the later RELEASE must read the earlier OFFSET.
    pub(super) rsx_sem_offsets: crate::rsx::RsxSemaphoreOffsets,
    pub(super) rsx_mirror_writes: bool,
    /// Access mode of the region holding the RSX context window's DMA
    /// control block, set by the host before the run.
    pub(super) rsx_window_access: cellgov_mem::RegionAccess,
    pub(super) rsx_flip: crate::rsx::flip::RsxFlipState,
    pub(super) rsx_methods: crate::rsx::method::NvMethodTable,
    pub(super) dma_queue: DmaQueue,
    /// Pending wake-at-guest-tick deadlines for parked units.
    /// Registered at park time, cancelled on early wake, fired by
    /// [`Runtime::fire_timer_wakes`] from a commit, from step entry, and
    /// from the all-blocked time warp.
    pub(super) timer_wakes: crate::timer_queue::TimerWakeQueue,
    pub(super) dma_latency: Box<dyn DmaLatencyModel>,
    /// The buffer [`crate::RuntimeStep::runnable`] travels in, back from
    /// the last recycling commit, so a step costs no allocation for it.
    pub(super) runnable_buf: Vec<UnitId>,
    /// What host-side code did during the last step, read through
    /// [`Runtime::observations`].
    pub(super) observations: crate::runtime::StepObservations,
    /// What the call records need from earlier steps; a restore clears it.
    pub(super) calls: crate::runtime::calls::CallTally,
    /// The token of the step [`Runtime::step`] last returned, until a
    /// commit closes it.
    pub(super) pending_commit: Option<crate::runtime::StepToken>,
    /// Counts the steps [`Runtime::step`] returned over the runtime's
    /// life. A restore leaves it alone, so no token repeats.
    pub(super) step_serial: u64,
    /// The first SPU thread-group error the host has not taken; see
    /// [`Runtime::take_spu_thread_failure`].
    pub(super) spu_thread_failure: Option<crate::runtime::spu_thread_stop::SpuThreadFailure>,
    /// The first MFC exception the host has not taken; see
    /// [`Runtime::take_mfc_exception`].
    pub(super) mfc_exception: Option<crate::runtime::mfc_exception::MfcException>,
    pub(super) lv2_host: Lv2Host,
    /// CellGov's hypervisor, which answers the hypercalls of threads with
    /// supervisor registers. Its first refusal stops the run.
    pub(super) hypervisor: cellgov_lv1::Hypervisor,
    /// The inputs of the hypervisor that wait for a runnable clock.
    pub(super) held_inputs: crate::runtime::held_inputs::HeldInputs,
    /// Whether the hypervisor gets an input ahead of a runnable clock, because
    /// the scheduler chose the input's unit.
    pub(super) input_ahead: bool,
    /// The areas of the physical SPUs that [`Runtime::open_spu_area`]
    /// opened.
    pub(super) spu_areas: crate::runtime::spu_area::SpuAreas,
    /// The channels of the GPU contexts that the hypervisor made. Their
    /// first refusal stops the run.
    pub(super) gpu: crate::runtime::rsx_channels::GpuChannels,
    /// The first host write that a register file could not settle. It
    /// stops the run; see [`Runtime::unsettled_host_write`].
    pub(super) unsettled_host_write: Option<crate::runtime::host_write::UnsettledHostWrite>,
    pub(super) syscall_responses: SyscallResponseTable,
    pub(super) spu_factory: Option<SpuFactory>,
    pub(super) ppu_factory: Option<PpuFactory>,
    pub(super) process_spawn_loader: Option<crate::runtime::types::ProcessSpawnLoader>,
    /// Spawned children parked behind a loader-staged init pass, in
    /// spawn order; drained by the host between steps. Snapshot-
    /// captured with the `Blocked` override it pairs with.
    pub(super) pending_child_inits: Vec<crate::runtime::types::PendingChildInit>,
    pub(super) scheduler: Box<dyn Scheduler>,
    pub(super) commit_pipeline: CommitPipeline,
    /// Space 0: the boot process's address space.
    pub(crate) memory: GuestMemory,
    /// Child address spaces, per-unit space tags, and process-shared
    /// mappings. Empty for single-process boots.
    pub(super) spaces: crate::runtime::spaces::SpaceTable,
    pub(super) time: GuestTicks,
    /// The highest time base any unit read so far. Every later time-base
    /// read returns no less, so the run has one time base.
    pub(super) time_base: u64,
    pub(super) epoch: Epoch,
    pub(super) budget_per_step: Budget,
    pub(super) steps_taken: usize,
    pub(super) max_steps: usize,
    pub(super) trace: TraceWriter,
    /// The unit the last step ran; `Runtime::commit_unchecked`
    /// attributes its batch to this unit.
    pub(super) last_scheduled_unit: Option<UnitId>,
    /// True when the just-completed step's dispatch transitioned at least
    /// one other unit into `Runnable`. Surfaced via `notify_yielded` so
    /// scheduler policy can distinguish wake-causing syscalls (`sema_post`,
    /// `event_flag_set`) from non-waking ones (`tty_write`,
    /// `ppu_thread_get_id`).
    pub(super) step_woke_others: bool,
    /// Which runnable PPU threads hold the PPE's hardware threads.
    pub(super) ppe_placement: crate::runtime::ppe_placement::PpePlacement,
    /// Seed for the base `RsxLabelWrite` effects resolve against
    /// (`base + offset`), used only while the LV2 RSX context has no
    /// reports base of its own; once `sys_rsx_context_allocate` runs,
    /// that context wins. Synthetic scenarios set the seed via
    /// [`Runtime::set_rsx_label_base`].
    pub(super) rsx_label_base: u32,
    pub(super) effects_buf: Vec<Effect>,
    pub(super) mode: RuntimeMode,
    /// Whether a trivial step may take the commit fast path.
    pub(super) trivial_commit_fast_path: bool,
    /// Monotonic over per-instruction state hashes; orthogonal to
    /// `steps_taken`, which counts `run_until_yield` invocations.
    pub(super) per_step_index: u64,
    pub(super) zoom_trace: TraceWriter,
    /// Set by [`Runtime::restore_into`], cleared by
    /// [`Runtime::set_scheduler`]; while it is set, [`Runtime::step`]
    /// returns [`super::StepError::SchedulerNotReinstalled`] in every
    /// build. Catches stepping with a scheduler whose
    /// internal sticky-streak / last-position state was carried over
    /// from before the restore.
    pub(super) scheduler_dirty_after_restore: bool,
    /// Cumulative count of `Effect::RsxLabelWrite` and `Effect::RsxReportTimerWrite`
    /// entries that the commit pipeline or the FIFO advance pass took to land.
    /// Not snapshot-captured.
    pub(super) rsx_label_writes_committed: u64,
    /// Cumulative count of `NV406E_SET_REFERENCE` dispatches across
    /// every `rsx_advance` invocation. Not snapshot-captured.
    pub(super) rsx_set_reference_dispatches: u64,
    /// Cumulative `sys_timer_usleep` / `sys_timer_sleep` dispatches.
    /// The timer path bypasses `Lv2Host::dispatch`, so this counter is
    /// the only host-side witness; the trace's `SyscallEntered` record
    /// also sees these but is suppressed under `FaultDriven`. Not
    /// snapshot-captured.
    pub(super) timer_sleep_dispatches: u64,
    /// FIFO consumer return-address stack; snapshot-captured.
    pub(super) rsx_call_stack: crate::rsx::RsxCallStack,
    /// Manifest gate for the FIFO consumer's cursor->MMIO
    /// writeback. Default `false`.
    pub(super) rsx_consume_fifo: bool,
    /// Cumulative count of `Effect::SharedWriteIntent`s applied via
    /// the `apply_lv2_effects` direct-commit path. Not
    /// snapshot-captured.
    pub(super) lv2_direct_committed_writes: u64,
    /// Committed guest stores into declared code; a snapshot does not
    /// capture it.
    pub(super) code_writes: crate::runtime::code_writes::CodeWriteWitness,
    /// The record of fetches from code before its instruction-modification
    /// sequence completed; a restore clears it.
    pub(super) code_coherence: crate::runtime::code_coherence::CodeCoherence,
    /// The host's debug observer; a snapshot does not capture it.
    pub(super) tap: Option<Box<dyn crate::runtime::RuntimeTap>>,
}
