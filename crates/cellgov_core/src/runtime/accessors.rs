//! Pure getters, setters, and field-shaped accessors over [`Runtime`].
//!
//! No business logic -- entries here are field plumbing only. Methods
//! that compute over multiple fields (e.g. `sync_state_hash`) live in
//! sibling submodules (`state_hash`, `step`, `commit_step`, etc.).

use cellgov_dma::DmaQueue;
#[cfg(test)]
use cellgov_effects::Effect;
use cellgov_event::UnitId;
use cellgov_lv2::{Lv2Host, PpuThreadInitState, SpuInitState};
use cellgov_mem::{GuestAddr, GuestMemory};
use cellgov_sync::{MailboxRegistry, SignalRegistry};
use cellgov_time::{Budget, Epoch, GuestTicks};
use cellgov_trace::TraceWriter;

use crate::registry::{RegisteredUnit, UnitRegistry};
use crate::rsx;
use crate::scheduler::Scheduler;
use crate::syscall_table::SyscallResponseTable;

use super::{Runtime, RuntimeMode};

impl Runtime {
    // -- trace --

    /// Main binary trace stream emitted by the runtime.
    #[inline]
    pub fn trace(&self) -> &TraceWriter {
        &self.trace
    }

    /// Empty unless a unit had a zoom-in window configured.
    #[inline]
    pub fn zoom_trace(&self) -> &TraceWriter {
        &self.zoom_trace
    }

    // -- registries --

    /// Immutable view of the unit registry.
    #[inline]
    pub fn registry(&self) -> &UnitRegistry {
        &self.registry
    }

    /// Mutable view of the unit registry, for test setup.
    #[cfg(test)]
    #[inline]
    pub(crate) fn registry_mut(&mut self) -> &mut UnitRegistry {
        &mut self.registry
    }

    /// Registers the unit `factory` builds from the id the registry
    /// assigns. See [`UnitRegistry::register_with`] for the id
    /// contract.
    ///
    /// # Panics
    ///
    /// Panics if the new unit reports an id other than the assigned
    /// one.
    pub fn register_unit_with<U, F>(&mut self, factory: F) -> UnitId
    where
        U: cellgov_exec::ExecutionUnit + Clone + 'static,
        F: FnOnce(UnitId) -> U,
    {
        self.registry.register_with(factory)
    }

    /// Iterates every registered unit mutably, in id order.
    pub fn units_mut(&mut self) -> impl Iterator<Item = (UnitId, &mut dyn RegisteredUnit)> + '_ {
        self.registry.iter_mut()
    }

    /// Holds `unit` at `status` until
    /// [`Runtime::clear_unit_status_override`] clears it. Does nothing
    /// for an unregistered id.
    pub fn set_unit_status_override(&mut self, unit: UnitId, status: cellgov_exec::UnitStatus) {
        self.registry.set_status_override(unit, status);
    }

    /// Returns `unit` to the status it reports for itself.
    pub fn clear_unit_status_override(&mut self, unit: UnitId) {
        self.registry.clear_status_override(unit);
    }

    /// Immutable view of the mailbox registry.
    #[inline]
    pub fn mailbox_registry(&self) -> &MailboxRegistry {
        &self.mailbox_registry
    }

    /// Mutable view of the mailbox registry.
    #[inline]
    pub fn mailbox_registry_mut(&mut self) -> &mut MailboxRegistry {
        &mut self.mailbox_registry
    }

    /// Immutable view of the signal registry.
    #[inline]
    pub fn signal_registry(&self) -> &SignalRegistry {
        &self.signal_registry
    }

    /// Mutable view of the signal registry.
    #[inline]
    pub fn signal_registry_mut(&mut self) -> &mut SignalRegistry {
        &mut self.signal_registry
    }

    // -- Hypervisor --

    /// CellGov's hypervisor, with its hypercall group states and its
    /// records.
    #[inline]
    pub fn hypervisor(&self) -> &cellgov_lv1::Hypervisor {
        &self.hypervisor
    }

    /// Applies `change` to the hypervisor with no hypercall; see
    /// `Hypervisor::apply_change_unchecked`.
    #[cfg(feature = "test-support")]
    pub fn apply_hypervisor_change_unchecked(&mut self, change: cellgov_lv1::StateChange) {
        self.hypervisor.apply_change_unchecked(change);
    }

    /// Makes CellGov's hypervisor answer repository reads and memory
    /// allocations for the firmware version `version`, such as `"4.93"`.
    /// Call it before the first step.
    pub fn set_hypervisor_firmware(&mut self, version: &str) {
        self.hypervisor.set_firmware(version);
    }

    /// Makes `service` give the plain bytes of the program segments that the
    /// kernel requests. Call it before the first step; see
    /// [`Hypervisor::set_segment_service`](cellgov_lv1::Hypervisor::set_segment_service).
    pub fn set_segment_service(
        &mut self,
        service: std::sync::Arc<dyn cellgov_lv1::SegmentService>,
    ) {
        self.hypervisor.set_segment_service(service);
    }

    /// Makes `search` translate the addresses of a type 1 SPE. Call it
    /// before the first step.
    pub fn set_spe_translator(&mut self, search: cellgov_lv1::SpeTranslator) {
        self.hypervisor.set_spe_translator(search);
    }

    /// Makes CellGov's hypervisor serve the console identity `identity`.
    /// Call it before the first step.
    pub fn set_hypervisor_console_identity(&mut self, identity: cellgov_lv1::ConsoleIdentity) {
        self.hypervisor.set_console_identity(identity);
    }

    /// Makes `source` give the sectors of the region `region` of the storage
    /// device `device`. Call it before the first step; see
    /// [`Hypervisor::set_sector_source`](cellgov_lv1::Hypervisor::set_sector_source).
    pub fn set_sector_source(
        &mut self,
        device: u64,
        region: u64,
        source: std::sync::Arc<dyn cellgov_lv1::SectorSource>,
    ) {
        self.hypervisor.set_sector_source(device, region, source);
    }

    /// Routes the line of the register file whose lowest word is at the
    /// real address `base` to the device interrupt `interrupt`. Call it
    /// before the first step.
    ///
    /// A line that is not routed reaches no interrupt. A second route of
    /// `base` replaces the first. The hypervisor keeps the route, and its
    /// end of interrupt on the interrupt's outlet reads the line too.
    pub fn route_register_line(&mut self, base: u64, interrupt: u64) {
        self.hypervisor.route_device_line(base, interrupt);
    }

    // -- LV2 --

    /// Immutable view of the LV2 host state.
    #[inline]
    pub fn lv2_host(&self) -> &Lv2Host {
        &self.lv2_host
    }

    /// Mutable view of the LV2 host state.
    #[inline]
    pub fn lv2_host_mut(&mut self) -> &mut Lv2Host {
        &mut self.lv2_host
    }

    /// Cumulative count of `Effect::RsxLabelWrite` and `Effect::RsxReportTimerWrite`
    /// entries that the commit pipeline or the FIFO advance pass took to land.
    #[inline]
    pub fn rsx_label_writes_committed(&self) -> u64 {
        self.rsx_label_writes_committed
    }

    /// Cumulative `sys_timer_usleep` / `sys_timer_sleep` dispatches
    /// through the runtime timer path, including zero-interval
    /// requests that yield instead of parking.
    #[inline]
    pub fn timer_sleep_dispatches(&self) -> u64 {
        self.timer_sleep_dispatches
    }

    /// Cumulative count of `NV406E_SET_REFERENCE` dispatches across
    /// every `rsx_advance` invocation.
    #[inline]
    pub fn rsx_set_reference_dispatches(&self) -> u64 {
        self.rsx_set_reference_dispatches
    }

    /// Cumulative count of `Effect::SharedWriteIntent`s applied via
    /// the `apply_lv2_effects` direct-commit path.
    #[inline]
    pub fn lv2_direct_committed_writes(&self) -> u64 {
        self.lv2_direct_committed_writes
    }

    /// Invoked when `Lv2Dispatch::RegisterSpu` or
    /// `Lv2Dispatch::RawSpuCreate` fires during `commit_step`.
    pub fn set_spu_factory<F>(&mut self, factory: F)
    where
        F: Fn(
                UnitId,
                SpuInitState,
            ) -> Result<Box<dyn RegisteredUnit>, super::types::SpuFactoryError>
            + 'static,
    {
        self.spu_factory = Some(Box::new(factory));
    }

    /// Invoked when `Lv2Dispatch::PpuThreadCreate` fires during `commit_step`.
    pub fn set_ppu_factory<F>(&mut self, factory: F)
    where
        F: Fn(UnitId, PpuThreadInitState) -> Box<dyn RegisteredUnit> + 'static,
    {
        self.ppu_factory = Some(Box::new(factory));
    }

    /// Invoked when `Lv2Dispatch::ProcessSpawn` fires; installs a
    /// spawned SELF's image into its fresh child-space memory. Spawn
    /// syscalls fail with `CELL_ENOSYS` while unset.
    pub fn set_process_spawn_loader<F>(&mut self, loader: F)
    where
        F: Fn(
                &[u8],
                &mut cellgov_mem::GuestMemory,
                super::spaces::AddressSpaceId,
                usize,
            )
                -> Result<super::types::SpawnedProcessImage, super::types::ProcessSpawnLoadError>
            + 'static,
    {
        self.process_spawn_loader = Some(Box::new(loader));
    }

    /// Install the debug observer the runtime reports writes and steps to.
    pub fn set_tap(&mut self, tap: Box<dyn super::RuntimeTap>) {
        self.tap = Some(tap);
    }

    /// True when a spawned child is parked behind a loader-staged init
    /// pass the host has not run yet.
    #[inline]
    pub fn has_pending_child_init(&self) -> bool {
        !self.pending_child_inits.is_empty()
    }

    /// Take every parked child, in spawn order. The caller runs each
    /// child's init pass and then calls [`Self::release_child_init`];
    /// a child taken and never released stays parked.
    pub fn take_pending_child_inits(&mut self) -> Vec<super::types::PendingChildInit> {
        std::mem::take(&mut self.pending_child_inits)
    }

    /// Immutable view of the syscall response table.
    #[inline]
    pub fn syscall_responses(&self) -> &SyscallResponseTable {
        &self.syscall_responses
    }

    /// Mutable view of the syscall response table.
    #[inline]
    pub fn syscall_responses_mut(&mut self) -> &mut SyscallResponseTable {
        &mut self.syscall_responses
    }

    // -- DMA --

    /// Immutable view of the in-flight DMA queue.
    #[inline]
    pub fn dma_queue(&self) -> &DmaQueue {
        &self.dma_queue
    }

    /// Returns the host-side observations from the most recent step attempt.
    ///
    /// This includes due events, time warps, and the commit. Read it after
    /// committing the step. DMA drained between steps adds its writes to
    /// this record. Placement writes are excluded.
    /// [`Runtime::step`] and a snapshot restore clear it, even if a step
    /// refuses before running a unit.
    #[inline]
    pub fn observations(&self) -> &super::StepObservations {
        &self.observations
    }

    // -- scheduler --

    /// Replace the runtime scheduler.
    pub fn set_scheduler<S: Scheduler + 'static>(&mut self, scheduler: S) {
        self.scheduler = Box::new(scheduler);
        self.scheduler_dirty_after_restore = false;
    }

    // -- mode / budget --

    /// Set the runtime trace / fault mode.
    pub fn set_mode(&mut self, mode: RuntimeMode) {
        self.mode = mode;
    }

    /// Current runtime trace / fault mode.
    pub fn mode(&self) -> RuntimeMode {
        self.mode
    }

    /// Allow or forbid the trivial-step commit fast path.
    ///
    /// A new runtime allows it. The fast path also needs
    /// [`RuntimeMode::FaultDriven`].
    pub fn set_trivial_commit_fast_path(&mut self, allowed: bool) {
        self.trivial_commit_fast_path = allowed;
    }

    /// Takes effect on the next `step()` call. See
    /// [`super::default_budget_for_mode`] for per-mode defaults.
    pub fn set_budget(&mut self, budget: Budget) {
        self.budget_per_step = budget;
    }

    /// Current per-step execution budget.
    pub fn budget(&self) -> Budget {
        self.budget_per_step
    }

    // -- memory --

    /// Immutable view of guest memory.
    #[inline]
    pub fn memory(&self) -> &GuestMemory {
        &self.memory
    }

    /// Mutable view of guest memory, for test setup.
    #[cfg(test)]
    #[inline]
    pub(crate) fn memory_mut(&mut self) -> &mut GuestMemory {
        &mut self.memory
    }

    /// Immutable view of space 0's load-reservation table; child
    /// spaces resolve via [`Runtime::space_reservations`].
    #[inline]
    pub fn reservations(&self) -> &cellgov_sync::ReservationTable {
        &self.reservations
    }

    /// Mutable view of space 0's load-reservation table, for test
    /// setup.
    #[cfg(test)]
    #[inline]
    pub(crate) fn reservations_mut(&mut self) -> &mut cellgov_sync::ReservationTable {
        &mut self.reservations
    }

    // -- RSX --

    /// Seed the base `RsxLabelWrite` effects resolve against.
    ///
    /// Only consulted while the LV2 RSX context has published no
    /// reports base; after `sys_rsx_context_allocate` the context's
    /// base wins over this seed.
    pub fn set_rsx_label_base(&mut self, addr: GuestAddr) {
        debug_assert!(
            addr.raw() <= u32::MAX as u64,
            "set_rsx_label_base: addr=0x{:016x} exceeds u32 storage width; \
             RSX label base lives in the 32-bit MMIO window",
            addr.raw(),
        );
        self.rsx_label_base = addr.raw() as u32;
    }

    /// Immutable view of the RSX FIFO cursor.
    #[inline]
    pub fn rsx_cursor(&self) -> &rsx::RsxFifoCursor {
        &self.rsx_cursor
    }

    /// Mutable view of the RSX FIFO cursor.
    #[inline]
    pub fn rsx_cursor_mut(&mut self) -> &mut rsx::RsxFifoCursor {
        &mut self.rsx_cursor
    }

    /// Host must have made the RSX region writable before enabling;
    /// otherwise every put-pointer store reserved-writes and the mirror
    /// never runs.
    pub fn set_rsx_mirror_writes(&mut self, enabled: bool) {
        self.rsx_mirror_writes = enabled;
    }

    /// Set the access mode the RSX context window's control block gets
    /// when `sys_rsx_context_allocate` maps it. `ReadWrite` until set.
    pub fn set_rsx_window_access(&mut self, access: cellgov_mem::RegionAccess) {
        self.rsx_window_access = access;
    }

    /// True when RSX control-register writes mirror into the cursor.
    #[inline]
    pub fn rsx_mirror_writes_enabled(&self) -> bool {
        self.rsx_mirror_writes
    }

    /// Honest FIFO consumer opt-in: when enabled, the cursor
    /// projects into MMIO `dma.ref`/`dma.get` after `rsx_advance`
    /// reaches the FIFO tail. Driven by the manifest
    /// `[rsx] consume` flag.
    pub fn set_rsx_consume_fifo(&mut self, enabled: bool) {
        self.rsx_consume_fifo = enabled;
    }

    /// True when the FIFO consumer's MMIO side effects are armed.
    #[inline]
    pub fn rsx_consume_fifo_enabled(&self) -> bool {
        self.rsx_consume_fifo
    }

    /// Immutable view of the RSX FIFO call stack.
    #[inline]
    pub fn rsx_call_stack(&self) -> &rsx::RsxCallStack {
        &self.rsx_call_stack
    }

    /// Immutable view of the RSX flip state.
    #[inline]
    pub fn rsx_flip(&self) -> &rsx::flip::RsxFlipState {
        &self.rsx_flip
    }

    /// Mutable view of the RSX flip state.
    #[inline]
    pub fn rsx_flip_mut(&mut self) -> &mut rsx::flip::RsxFlipState {
        &mut self.rsx_flip
    }

    // -- lifecycle --

    /// Drops all runtime state except [`GuestMemory`].
    pub fn into_memory(self) -> GuestMemory {
        self.memory
    }

    /// The tick of the last step or warp.
    ///
    /// After a step, this is the clock of the unit that stepped, at the
    /// end of its step. Each unit keeps its own clock
    /// ([`crate::registry::UnitRegistry::clock`]). With several units,
    /// this value can move backwards from one step to the next.
    #[inline]
    pub fn time(&self) -> GuestTicks {
        self.time
    }

    /// Number of pending timer wakes.
    #[inline]
    pub fn timer_wakes_pending(&self) -> usize {
        self.timer_wakes.len()
    }

    #[cfg(test)]
    pub(crate) fn timer_wakes_cancel_for_test(&mut self, unit: cellgov_event::UnitId) -> bool {
        self.timer_wakes.cancel(unit)
    }

    /// Advances only at commit boundaries; `step()` never advances it.
    #[inline]
    pub fn epoch(&self) -> Epoch {
        self.epoch
    }

    /// Number of `step()` calls completed so far.
    #[inline]
    pub fn steps_taken(&self) -> usize {
        self.steps_taken
    }

    /// Step-count cap before `step()` returns `MaxStepsExceeded`.
    #[inline]
    pub fn max_steps(&self) -> usize {
        self.max_steps
    }

    // -- test-only --

    #[cfg(test)]
    pub(crate) fn effects_buf_mut_for_tests(&mut self) -> &mut Vec<Effect> {
        &mut self.effects_buf
    }

    #[cfg(test)]
    pub(crate) fn effects_buf_capacity_for_tests(&self) -> usize {
        self.effects_buf.capacity()
    }

    #[cfg(test)]
    pub(crate) fn runnable_buf_capacity_for_tests(&self) -> usize {
        self.runnable_buf.capacity()
    }

    #[cfg(test)]
    pub(crate) fn per_step_index_for_tests(&self) -> u64 {
        self.per_step_index
    }
}
