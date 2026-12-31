//! Object-safe view of [`ExecutionUnit`] for the runtime registry.
//! [`ExecutionUnit`] has an associated `Snapshot` so it is not
//! object-safe; [`RegisteredUnit`] mirrors the runtime-visible methods
//! and is blanket-impl'd for every `U: ExecutionUnit + Clone + 'static`.

use core::any::Any;

use cellgov_effects::Effect;
use cellgov_event::UnitId;
use cellgov_exec::{
    BoundaryRegisters, ChannelPort, CodeEvent, ExecutionContext, ExecutionStepResult,
    ExecutionUnit, ExternalRaiser, FaultRegisterDump, PpuFingerprint, ProblemStateError,
    RestartError, RetiredBarrier, SaveRestore, SignalNotifier, SpuFingerprint, StopRegisters,
    UnitStatus, UnsourcedChannels,
};
use cellgov_time::{Budget, GuestTicks};

/// Object-safe view of an execution unit.
///
/// Method contracts mirror [`ExecutionUnit`]; see that trait for
/// the authoritative docs.
pub trait RegisteredUnit: 'static {
    /// Stable id assigned at registration.
    fn unit_id(&self) -> UnitId;

    /// Deep-clone guest state behind a fresh box.
    ///
    /// Observers held in shared pointers may remain shared across a
    /// snapshot fork. They report diagnostics and do not affect guest
    /// execution.
    fn clone_box(&self) -> Box<dyn RegisteredUnit>;

    /// Coarse runnability state queried by the scheduler.
    fn status(&self) -> UnitStatus;

    /// Run the unit until it yields.
    fn run_until_yield(
        &mut self,
        budget: Budget,
        ctx: &ExecutionContext<'_>,
        effects: &mut Vec<Effect>,
    ) -> ExecutionStepResult;

    /// Drain per-instruction state fingerprints retired during the most
    /// recent `run_until_yield`. See [`ExecutionUnit::drain_retired_state_hashes`].
    fn drain_retired_state_hashes(&mut self) -> Vec<(u64, u64)>;

    /// Drain full-register snapshots collected inside the zoom-in window.
    /// See [`ExecutionUnit::drain_retired_state_full`].
    fn drain_retired_state_full(&mut self) -> Vec<(u64, u64, PpuFingerprint)>;

    /// Drain SPU per-instruction state hashes. See
    /// [`ExecutionUnit::drain_retired_spu_state_hashes`].
    fn drain_retired_spu_state_hashes(&mut self) -> Vec<(u64, u64, u64)>;

    /// Drain SPU full-state snapshots collected inside the zoom-in
    /// window. See [`ExecutionUnit::drain_retired_spu_state_full`].
    fn drain_retired_spu_state_full(&mut self) -> Vec<(u64, u64, SpuFingerprint)>;

    /// Drain the barrier instructions retired during the most recent
    /// `run_until_yield`. See [`ExecutionUnit::drain_barriers`].
    fn drain_barriers(&mut self) -> Vec<RetiredBarrier>;

    /// Drain the code-coherence events retired during the most recent
    /// `run_until_yield`. See [`ExecutionUnit::drain_code_events`].
    fn drain_code_events(&mut self) -> Vec<CodeEvent>;

    /// Drain instruction-variant profiling data.
    /// See [`ExecutionUnit::drain_profile_insns`].
    fn drain_profile_insns(&mut self) -> Vec<(&'static str, u64)>;

    /// Drain adjacent-pair profiling data.
    /// See [`ExecutionUnit::drain_profile_pairs`].
    fn drain_profile_pairs(&mut self) -> Vec<((&'static str, &'static str), u64)>;

    /// Notify the unit that guest memory in `[addr, addr+len)` was written.
    /// See [`ExecutionUnit::invalidate_code`] for the must-override contract.
    ///
    /// The call must not change what [`Self::status`] reports: the
    /// registry calls it without marking the unit's status lane stale.
    fn invalidate_code(&mut self, addr: u64, len: u64);

    /// Whether this unit caches decoded guest code.
    fn caches_code(&self) -> bool;

    /// Whether this unit is a PPE hardware thread. See
    /// [`ExecutionUnit::shares_ppe_issue`].
    fn shares_ppe_issue(&self) -> bool;

    /// The PPE hardware thread of the unit's last step. See
    /// [`ExecutionUnit::ppe_thread`].
    fn ppe_thread(&self) -> Option<u8>;

    /// Whether the unit's thread is in problem state. See
    /// [`ExecutionUnit::in_problem_state`].
    fn in_problem_state(&self) -> bool;

    /// The SRR0 and SRR1 of a system call at the unit's pc. See
    /// [`ExecutionUnit::system_call_save_restore`].
    fn system_call_save_restore(&self) -> Option<SaveRestore>;

    /// The registers at the unit's next instruction boundary. See
    /// [`ExecutionUnit::boundary_registers`].
    fn boundary_registers(&self, tick: GuestTicks, time_base: u64) -> Option<BoundaryRegisters>;

    /// The guest tick at which the unit's decrementer reaches 0. See
    /// [`ExecutionUnit::decrementer_zero`].
    fn decrementer_zero(&self, tick: GuestTicks, time_base: u64) -> Option<GuestTicks>;

    /// Writes the unit's decrementer. See
    /// [`ExecutionUnit::write_decrementer`].
    fn write_decrementer(&mut self, value: u32, tick: GuestTicks, time_base: u64) -> bool;

    /// Gives the thread a page table and large page sizes. See
    /// [`ExecutionUnit::load_page_table`].
    fn load_page_table(&mut self, sdr1: u64, lb: u8) -> bool;

    /// Whether the thread takes a page table load. See
    /// [`ExecutionUnit::takes_page_table`].
    fn takes_page_table(&self) -> bool;

    /// Sets the thread's data address breakpoint registers. See
    /// [`ExecutionUnit::set_data_breakpoint`].
    fn set_data_breakpoint(&mut self, dabr: u64, dabrx: u64) -> bool;

    /// Raises the thread's external exception. See
    /// [`ExecutionUnit::raise_external_exception`].
    fn raise_external_exception(&mut self, raiser: ExternalRaiser) -> bool;

    /// Whether the thread holds an external exception. See
    /// [`ExecutionUnit::holds_external_exception`].
    fn holds_external_exception(&self) -> bool;

    /// Clears the thread's external exception. See
    /// [`ExecutionUnit::clear_external_exception`].
    fn clear_external_exception(&mut self) -> bool;

    /// Raises the thread's mediated external exception. See
    /// [`ExecutionUnit::raise_mediated_external_exception`].
    fn raise_mediated_external_exception(&mut self) -> bool;

    /// Clears the thread's mediated external exception. See
    /// [`ExecutionUnit::clear_mediated_external_exception`].
    fn clear_mediated_external_exception(&mut self) -> bool;

    /// Moves the thread to its external interrupt vector after a mediated
    /// take. See [`ExecutionUnit::enter_mediated_external_vector`].
    fn enter_mediated_external_vector(&mut self) -> bool;

    /// Returns the thread to the interrupted instruction after a mediated
    /// take. See [`ExecutionUnit::resume_from_mediated_take`].
    fn resume_from_mediated_take(&mut self) -> bool;

    /// The PPE thread's issue pressure. See
    /// [`ExecutionUnit::ppe_issue_pressure`].
    fn ppe_issue_pressure(&self) -> cellgov_exec::PpeIssuePressure;

    /// The PPE thread whose data ERAT entries this thread took last. See
    /// [`ExecutionUnit::ppe_derat_source`].
    fn ppe_derat_source(&self) -> Option<UnitId>;

    /// Shadow hit/miss counters. See [`ExecutionUnit::shadow_stats`].
    fn shadow_stats(&self) -> (u64, u64);

    /// Hash of the unit's private memory, or `None`. See
    /// [`ExecutionUnit::local_memory_hash`].
    fn local_memory_hash(&self) -> Option<u64>;

    /// Current register snapshot for diagnostic dumps. See
    /// [`ExecutionUnit::register_dump`].
    fn register_dump(&self) -> Option<FaultRegisterDump>;

    /// The unit's self-stopped state. See
    /// [`ExecutionUnit::stop_registers`].
    fn stop_registers(&self) -> Option<StopRegisters>;

    /// Resume a self-stopped unit. See [`ExecutionUnit::restart`].
    ///
    /// # Errors
    ///
    /// [`RestartError::NotStopped`] when the unit holds no stopped state.
    fn restart(&mut self) -> Result<(), RestartError>;

    /// The `SPU_Status` word. See [`ExecutionUnit::spu_status`].
    fn spu_status(&self) -> Option<u32>;

    /// The channel access the unit stalled on. See
    /// [`ExecutionUnit::channel_stall`].
    fn channel_stall(&self) -> Option<cellgov_exec::ChannelStall>;

    /// The tick the unit's own clock ends its stall at. See
    /// [`ExecutionUnit::event_deadline`].
    fn event_deadline(&self) -> Option<cellgov_time::GuestTicks>;

    /// The line of the unit's local reservation. See
    /// [`ExecutionUnit::local_reservation`].
    fn local_reservation(&self) -> Option<u64>;

    /// The time base the last step read. See
    /// [`ExecutionUnit::time_base_read`].
    fn time_base_read(&self) -> Option<u64>;

    /// Land an MFC get's bytes in the unit's local store. See
    /// [`ExecutionUnit::land_local_store`].
    ///
    /// # Errors
    ///
    /// As for [`ExecutionUnit::land_local_store`].
    fn land_local_store(&mut self, lsa: u32, bytes: &[u8]) -> Result<(), ProblemStateError>;

    /// Read bytes of the unit's local store. See
    /// [`ExecutionUnit::read_local_store`].
    ///
    /// # Errors
    ///
    /// As for [`ExecutionUnit::read_local_store`].
    fn read_local_store(&self, lsa: u32, len: u32) -> Result<Vec<u8>, ProblemStateError>;

    /// Start the list commands no queued command holds any more. See
    /// [`ExecutionUnit::start_held_lists`].
    fn start_held_lists(&mut self, view: cellgov_exec::MfcOrderingView) -> Vec<Effect>;

    /// Whether the unit holds a list command. See
    /// [`ExecutionUnit::holds_list`].
    fn holds_list(&self) -> bool;

    /// An `SPU_RunCntl` stop request. See [`ExecutionUnit::request_stop`].
    ///
    /// # Errors
    ///
    /// [`ProblemStateError::NoProblemState`] for a unit without SPE
    /// problem-state registers.
    fn request_stop(&mut self, waiting: bool) -> Result<(), ProblemStateError>;

    /// Write `SPU_NPC`. See [`ExecutionUnit::write_npc`].
    ///
    /// # Errors
    ///
    /// [`ProblemStateError::NoProblemState`] or
    /// [`ProblemStateError::Running`].
    fn write_npc(&mut self, npc: u32) -> Result<(), ProblemStateError>;

    /// Write a signal-notification register. See
    /// [`ExecutionUnit::write_signal`].
    ///
    /// # Errors
    ///
    /// [`ProblemStateError::NoProblemState`] for a unit without SPE
    /// problem-state registers.
    fn write_signal(
        &mut self,
        register: SignalNotifier,
        value: u32,
    ) -> Result<(), ProblemStateError>;

    /// Read one half of a channel. See
    /// [`ExecutionUnit::read_channel_port`].
    ///
    /// # Errors
    ///
    /// [`ProblemStateError::NoProblemState`] for a unit without SPU
    /// channels.
    fn read_channel_port(&self, port: ChannelPort) -> Result<Option<u32>, ProblemStateError>;

    /// Write one half of a channel. See
    /// [`ExecutionUnit::write_channel_port`].
    ///
    /// # Errors
    ///
    /// [`ProblemStateError::NoProblemState`] for a unit without SPU
    /// channels.
    fn write_channel_port(
        &mut self,
        port: ChannelPort,
        value: u32,
    ) -> Result<bool, ProblemStateError>;

    /// The channel words that no source gives. See
    /// [`ExecutionUnit::unsourced_channels`].
    fn unsourced_channels(&self) -> UnsourcedChannels;

    /// Follows a store to a channel that the runtime holds. See
    /// [`ExecutionUnit::mark_channel_port`].
    fn mark_channel_port(&mut self, port: ChannelPort, sourced: bool);

    /// Bring the counts and the events of the SPU channels up to date. See
    /// [`ExecutionUnit::refresh_channels`].
    fn refresh_channels(&mut self, ctx: &ExecutionContext<'_>);

    /// Puts the unit behind the area of a physical SPU. See
    /// [`ExecutionUnit::enter_spu_area`].
    fn enter_spu_area(&mut self);

    /// Takes the local-store ranges that the unit's instructions wrote. See
    /// [`ExecutionUnit::drain_local_store_writes`].
    fn drain_local_store_writes(&mut self) -> Vec<(u32, u32)>;

    /// Takes the word that the unit's last MFC command left in `MFC_DAR`. See
    /// [`ExecutionUnit::take_mfc_address`].
    fn take_mfc_address(&mut self) -> Option<u64>;

    /// Halts the SPU decrementer or ends the halt. See
    /// [`ExecutionUnit::halt_decrementer`].
    fn halt_decrementer(&mut self, halted: bool, now: GuestTicks);

    /// The local storage limit. See [`ExecutionUnit::local_storage_limit`].
    fn local_storage_limit(&self) -> Option<u32>;

    /// Sets the local storage limit. See
    /// [`ExecutionUnit::set_local_storage_limit`].
    ///
    /// # Errors
    ///
    /// - [`ProblemStateError::NoProblemState`] for a unit without a local
    ///   store.
    /// - [`ProblemStateError::Running`] while the unit runs.
    /// - [`ProblemStateError::Refused`] for a unit that CellGov refused.
    fn set_local_storage_limit(&mut self, limit: u32) -> Result<(), ProblemStateError>;

    /// Set a signal-notification register's mode. See
    /// [`ExecutionUnit::set_signal_logical_or`].
    ///
    /// # Errors
    ///
    /// [`ProblemStateError::NoProblemState`] for a unit without SPE
    /// problem-state registers.
    fn set_signal_logical_or(
        &mut self,
        register: SignalNotifier,
        logical_or: bool,
    ) -> Result<(), ProblemStateError>;

    /// Read `SPU_Out_Mbox`. See [`ExecutionUnit::read_out_mbox`].
    ///
    /// # Errors
    ///
    /// [`ProblemStateError::NoProblemState`] for a unit without SPE
    /// problem-state registers.
    fn read_out_mbox(&mut self) -> Result<Option<u32>, ProblemStateError>;

    /// Connect `SPU_WrOutIntrMbox` to a reader. See
    /// [`ExecutionUnit::connect_out_intr_mbox`].
    ///
    /// # Errors
    ///
    /// [`ProblemStateError::NoProblemState`] for a unit without SPE
    /// problem-state registers.
    fn connect_out_intr_mbox(&mut self) -> Result<(), ProblemStateError>;

    /// Read `SPU_Out_Intr_Mbox`. See
    /// [`ExecutionUnit::read_out_intr_mbox`].
    ///
    /// # Errors
    ///
    /// [`ProblemStateError::NoProblemState`] for a unit without SPE
    /// problem-state registers.
    fn read_out_intr_mbox(&mut self) -> Result<Option<u32>, ProblemStateError>;

    /// Take the interrupt a write to `SPU_WrOutIntrMbox` sent. See
    /// [`ExecutionUnit::take_out_intr_mbox_interrupt`].
    fn take_out_intr_mbox_interrupt(&mut self) -> bool;

    /// The unread outbound mailbox messages. See
    /// [`ExecutionUnit::out_mailboxes`].
    fn out_mailboxes(&self) -> Option<cellgov_exec::OutMailboxes>;

    /// Upcast for callers that need to downcast to a concrete unit
    /// type to inspect state the trait does not expose.
    fn as_any(&self) -> &dyn Any;
}

impl<U: ExecutionUnit + Clone + 'static> RegisteredUnit for U {
    #[inline]
    fn unit_id(&self) -> UnitId {
        ExecutionUnit::unit_id(self)
    }

    #[inline]
    fn clone_box(&self) -> Box<dyn RegisteredUnit> {
        Box::new(self.clone())
    }

    #[inline]
    fn status(&self) -> UnitStatus {
        ExecutionUnit::status(self)
    }

    #[inline]
    fn run_until_yield(
        &mut self,
        budget: Budget,
        ctx: &ExecutionContext<'_>,
        effects: &mut Vec<Effect>,
    ) -> ExecutionStepResult {
        ExecutionUnit::run_until_yield(self, budget, ctx, effects)
    }

    #[inline]
    fn drain_retired_state_hashes(&mut self) -> Vec<(u64, u64)> {
        ExecutionUnit::drain_retired_state_hashes(self)
    }

    #[inline]
    fn drain_retired_state_full(&mut self) -> Vec<(u64, u64, PpuFingerprint)> {
        ExecutionUnit::drain_retired_state_full(self)
    }

    #[inline]
    fn drain_retired_spu_state_hashes(&mut self) -> Vec<(u64, u64, u64)> {
        ExecutionUnit::drain_retired_spu_state_hashes(self)
    }

    #[inline]
    fn drain_retired_spu_state_full(&mut self) -> Vec<(u64, u64, SpuFingerprint)> {
        ExecutionUnit::drain_retired_spu_state_full(self)
    }

    #[inline]
    fn drain_barriers(&mut self) -> Vec<RetiredBarrier> {
        ExecutionUnit::drain_barriers(self)
    }

    #[inline]
    fn drain_code_events(&mut self) -> Vec<CodeEvent> {
        ExecutionUnit::drain_code_events(self)
    }

    #[inline]
    fn drain_profile_insns(&mut self) -> Vec<(&'static str, u64)> {
        ExecutionUnit::drain_profile_insns(self)
    }

    #[inline]
    fn drain_profile_pairs(&mut self) -> Vec<((&'static str, &'static str), u64)> {
        ExecutionUnit::drain_profile_pairs(self)
    }

    #[inline]
    fn invalidate_code(&mut self, addr: u64, len: u64) {
        ExecutionUnit::invalidate_code(self, addr, len)
    }

    #[inline]
    fn caches_code(&self) -> bool {
        ExecutionUnit::caches_code(self)
    }

    #[inline]
    fn shares_ppe_issue(&self) -> bool {
        ExecutionUnit::shares_ppe_issue(self)
    }

    #[inline]
    fn ppe_thread(&self) -> Option<u8> {
        ExecutionUnit::ppe_thread(self)
    }

    #[inline]
    fn in_problem_state(&self) -> bool {
        ExecutionUnit::in_problem_state(self)
    }

    #[inline]
    fn system_call_save_restore(&self) -> Option<SaveRestore> {
        ExecutionUnit::system_call_save_restore(self)
    }

    #[inline]
    fn boundary_registers(&self, tick: GuestTicks, time_base: u64) -> Option<BoundaryRegisters> {
        ExecutionUnit::boundary_registers(self, tick, time_base)
    }

    #[inline]
    fn decrementer_zero(&self, tick: GuestTicks, time_base: u64) -> Option<GuestTicks> {
        ExecutionUnit::decrementer_zero(self, tick, time_base)
    }

    #[inline]
    fn write_decrementer(&mut self, value: u32, tick: GuestTicks, time_base: u64) -> bool {
        ExecutionUnit::write_decrementer(self, value, tick, time_base)
    }

    #[inline]
    fn load_page_table(&mut self, sdr1: u64, lb: u8) -> bool {
        ExecutionUnit::load_page_table(self, sdr1, lb)
    }

    #[inline]
    fn takes_page_table(&self) -> bool {
        ExecutionUnit::takes_page_table(self)
    }

    #[inline]
    fn set_data_breakpoint(&mut self, dabr: u64, dabrx: u64) -> bool {
        ExecutionUnit::set_data_breakpoint(self, dabr, dabrx)
    }

    #[inline]
    fn raise_external_exception(&mut self, raiser: ExternalRaiser) -> bool {
        ExecutionUnit::raise_external_exception(self, raiser)
    }

    #[inline]
    fn holds_external_exception(&self) -> bool {
        ExecutionUnit::holds_external_exception(self)
    }

    #[inline]
    fn clear_external_exception(&mut self) -> bool {
        ExecutionUnit::clear_external_exception(self)
    }

    #[inline]
    fn raise_mediated_external_exception(&mut self) -> bool {
        ExecutionUnit::raise_mediated_external_exception(self)
    }

    #[inline]
    fn clear_mediated_external_exception(&mut self) -> bool {
        ExecutionUnit::clear_mediated_external_exception(self)
    }

    #[inline]
    fn enter_mediated_external_vector(&mut self) -> bool {
        ExecutionUnit::enter_mediated_external_vector(self)
    }

    #[inline]
    fn resume_from_mediated_take(&mut self) -> bool {
        ExecutionUnit::resume_from_mediated_take(self)
    }

    #[inline]
    fn ppe_issue_pressure(&self) -> cellgov_exec::PpeIssuePressure {
        ExecutionUnit::ppe_issue_pressure(self)
    }

    #[inline]
    fn ppe_derat_source(&self) -> Option<UnitId> {
        ExecutionUnit::ppe_derat_source(self)
    }

    #[inline]
    fn shadow_stats(&self) -> (u64, u64) {
        ExecutionUnit::shadow_stats(self)
    }

    #[inline]
    fn local_memory_hash(&self) -> Option<u64> {
        ExecutionUnit::local_memory_hash(self)
    }

    #[inline]
    fn register_dump(&self) -> Option<FaultRegisterDump> {
        ExecutionUnit::register_dump(self)
    }

    #[inline]
    fn stop_registers(&self) -> Option<StopRegisters> {
        ExecutionUnit::stop_registers(self)
    }

    #[inline]
    fn restart(&mut self) -> Result<(), RestartError> {
        ExecutionUnit::restart(self)
    }

    #[inline]
    fn spu_status(&self) -> Option<u32> {
        ExecutionUnit::spu_status(self)
    }

    #[inline]
    fn channel_stall(&self) -> Option<cellgov_exec::ChannelStall> {
        ExecutionUnit::channel_stall(self)
    }

    #[inline]
    fn event_deadline(&self) -> Option<cellgov_time::GuestTicks> {
        ExecutionUnit::event_deadline(self)
    }

    #[inline]
    fn local_reservation(&self) -> Option<u64> {
        ExecutionUnit::local_reservation(self)
    }

    #[inline]
    fn time_base_read(&self) -> Option<u64> {
        ExecutionUnit::time_base_read(self)
    }

    #[inline]
    fn land_local_store(&mut self, lsa: u32, bytes: &[u8]) -> Result<(), ProblemStateError> {
        ExecutionUnit::land_local_store(self, lsa, bytes)
    }

    #[inline]
    fn read_local_store(&self, lsa: u32, len: u32) -> Result<Vec<u8>, ProblemStateError> {
        ExecutionUnit::read_local_store(self, lsa, len)
    }

    #[inline]
    fn start_held_lists(&mut self, view: cellgov_exec::MfcOrderingView) -> Vec<Effect> {
        ExecutionUnit::start_held_lists(self, view)
    }

    #[inline]
    fn holds_list(&self) -> bool {
        ExecutionUnit::holds_list(self)
    }

    #[inline]
    fn request_stop(&mut self, waiting: bool) -> Result<(), ProblemStateError> {
        ExecutionUnit::request_stop(self, waiting)
    }

    #[inline]
    fn write_npc(&mut self, npc: u32) -> Result<(), ProblemStateError> {
        ExecutionUnit::write_npc(self, npc)
    }

    #[inline]
    fn write_signal(
        &mut self,
        register: SignalNotifier,
        value: u32,
    ) -> Result<(), ProblemStateError> {
        ExecutionUnit::write_signal(self, register, value)
    }

    #[inline]
    fn read_channel_port(&self, port: ChannelPort) -> Result<Option<u32>, ProblemStateError> {
        ExecutionUnit::read_channel_port(self, port)
    }

    #[inline]
    fn write_channel_port(
        &mut self,
        port: ChannelPort,
        value: u32,
    ) -> Result<bool, ProblemStateError> {
        ExecutionUnit::write_channel_port(self, port, value)
    }

    #[inline]
    fn unsourced_channels(&self) -> UnsourcedChannels {
        ExecutionUnit::unsourced_channels(self)
    }

    #[inline]
    fn mark_channel_port(&mut self, port: ChannelPort, sourced: bool) {
        ExecutionUnit::mark_channel_port(self, port, sourced);
    }

    #[inline]
    fn refresh_channels(&mut self, ctx: &ExecutionContext<'_>) {
        ExecutionUnit::refresh_channels(self, ctx);
    }

    #[inline]
    fn enter_spu_area(&mut self) {
        ExecutionUnit::enter_spu_area(self);
    }

    #[inline]
    fn drain_local_store_writes(&mut self) -> Vec<(u32, u32)> {
        ExecutionUnit::drain_local_store_writes(self)
    }

    #[inline]
    fn take_mfc_address(&mut self) -> Option<u64> {
        ExecutionUnit::take_mfc_address(self)
    }

    #[inline]
    fn halt_decrementer(&mut self, halted: bool, now: GuestTicks) {
        ExecutionUnit::halt_decrementer(self, halted, now);
    }

    #[inline]
    fn local_storage_limit(&self) -> Option<u32> {
        ExecutionUnit::local_storage_limit(self)
    }

    #[inline]
    fn set_local_storage_limit(&mut self, limit: u32) -> Result<(), ProblemStateError> {
        ExecutionUnit::set_local_storage_limit(self, limit)
    }

    #[inline]
    fn set_signal_logical_or(
        &mut self,
        register: SignalNotifier,
        logical_or: bool,
    ) -> Result<(), ProblemStateError> {
        ExecutionUnit::set_signal_logical_or(self, register, logical_or)
    }

    #[inline]
    fn read_out_mbox(&mut self) -> Result<Option<u32>, ProblemStateError> {
        ExecutionUnit::read_out_mbox(self)
    }

    #[inline]
    fn connect_out_intr_mbox(&mut self) -> Result<(), ProblemStateError> {
        ExecutionUnit::connect_out_intr_mbox(self)
    }

    #[inline]
    fn read_out_intr_mbox(&mut self) -> Result<Option<u32>, ProblemStateError> {
        ExecutionUnit::read_out_intr_mbox(self)
    }

    #[inline]
    fn take_out_intr_mbox_interrupt(&mut self) -> bool {
        ExecutionUnit::take_out_intr_mbox_interrupt(self)
    }

    #[inline]
    fn out_mailboxes(&self) -> Option<cellgov_exec::OutMailboxes> {
        ExecutionUnit::out_mailboxes(self)
    }

    #[inline]
    fn as_any(&self) -> &dyn Any {
        self
    }
}
