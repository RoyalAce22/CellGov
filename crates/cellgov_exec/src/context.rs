//! The readonly view exposed to a running execution unit.
//!
//! The shared memory view is frozen for the duration of a single
//! `run_until_yield` call; new commits become visible only on the
//! unit's next scheduled invocation. Enforced structurally via the
//! immutable borrow of `GuestMemory` held by `ExecutionContext`.

use crate::interrupt_return::CompareFields;
use crate::unit::PpeIssuePressure;
use cellgov_event::UnitId;
use cellgov_mem::GuestMemory;
use cellgov_sync::ReservationTable;
use cellgov_time::GuestTicks;

/// Readonly view of runtime state passed into `run_until_yield`.
///
/// Units publish changes only by emitting `Effect` packets in their
/// step result. The one write through the context is the flag
/// [`Self::inbound_mailbox`] and [`Self::mailbox_occupancy`] set, which
/// records a read and carries no guest state.
#[derive(Debug, Clone, Copy)]
pub struct ExecutionContext<'a> {
    memory: &'a GuestMemory,
    received: &'a [u32],
    syscall_return: Option<u64>,
    register_writes: &'a [(u8, u64)],
    reservations: Option<&'a ReservationTable>,
    current_tick: GuestTicks,
    /// When `true`, units that support per-instruction state
    /// fingerprinting must capture `(pc, state_hash)` on every
    /// retired instruction so the runtime can drain them via
    /// `drain_retired_state_hashes`.
    trace_per_step: bool,
    outstanding_dma_tags: u32,
    list_stall_tags: u32,
    dma_queue_occupancy: u32,
    dma_barrier_tags: u32,
    dma_queue_barrier: bool,
    dma_next_sequence: u64,
    oldest_mfc_transfer: Option<u64>,
    inbound_mailbox: &'a [u32],
    /// Set when the unit reads [`Self::inbound_mailbox`], so the
    /// runtime knows the step read its mailbox. It records what the
    /// unit observed and carries no guest state.
    mailbox_read: Option<&'a core::cell::Cell<bool>>,
    ppe_siblings: u32,
    ppe_sibling_pressure: PpeIssuePressure,
    ppe_older_sibling: bool,
    time_base: u64,
    resumed: Option<ResumeKind>,
    compare_fields: Option<CompareFields>,
}

/// Why a unit was not runnable at a clock sync before it resumed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResumeKind {
    /// One of these kept it from running:
    ///
    /// - It blocked.
    /// - It stopped.
    /// - A hold such as a suspended thread group kept it.
    Woken,
    /// It stayed runnable and waited only for a PPE hardware thread.
    Preempted,
}

/// The queued MFC commands of one unit that a new command of the unit
/// can wait behind.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MfcOrderingView {
    /// Tag groups with a queued command, one bit per group.
    pub outstanding_tags: u32,
    /// Tag groups with a queued tag barrier, one bit per group.
    pub barrier_tags: u32,
    /// The queue holds a barrier command.
    pub queue_barrier: bool,
}

impl MfcOrderingView {
    /// The view of `issuer`'s commands in `queue`.
    pub fn of_issuer(queue: &cellgov_dma::DmaQueue, issuer: UnitId) -> Self {
        let (_, outstanding_tags) = queue.issuer_view(issuer);
        let (barrier_tags, queue_barrier) = queue.issuer_barriers(issuer);
        Self {
            outstanding_tags,
            barrier_tags,
            queue_barrier,
        }
    }
}

impl<'a> ExecutionContext<'a> {
    /// Context over the given committed memory with no pending inputs.
    #[inline]
    pub const fn new(memory: &'a GuestMemory) -> Self {
        Self {
            memory,
            received: &[],
            syscall_return: None,
            register_writes: &[],
            reservations: None,
            current_tick: GuestTicks::ZERO,
            trace_per_step: false,
            outstanding_dma_tags: 0,
            list_stall_tags: 0,
            dma_queue_occupancy: 0,
            dma_barrier_tags: 0,
            dma_queue_barrier: false,
            dma_next_sequence: 0,
            oldest_mfc_transfer: None,
            inbound_mailbox: &[],
            mailbox_read: None,
            ppe_siblings: 0,
            ppe_sibling_pressure: PpeIssuePressure::NONE,
            ppe_older_sibling: false,
            time_base: 0,
            resumed: None,
            compare_fields: None,
        }
    }

    /// Context carrying messages the runtime drained for this unit
    /// during the preceding commit cycle.
    #[inline]
    pub fn with_received(memory: &'a GuestMemory, received: &'a [u32]) -> Self {
        Self {
            memory,
            received,
            syscall_return: None,
            register_writes: &[],
            reservations: None,
            current_tick: GuestTicks::ZERO,
            trace_per_step: false,
            outstanding_dma_tags: 0,
            list_stall_tags: 0,
            dma_queue_occupancy: 0,
            dma_barrier_tags: 0,
            dma_queue_barrier: false,
            dma_next_sequence: 0,
            oldest_mfc_transfer: None,
            inbound_mailbox: &[],
            mailbox_read: None,
            ppe_siblings: 0,
            ppe_sibling_pressure: PpeIssuePressure::NONE,
            ppe_older_sibling: false,
            time_base: 0,
            resumed: None,
            compare_fields: None,
        }
    }

    /// Context for resuming a unit whose previous step yielded
    /// `YieldReason::Syscall` and was serviced with an immediate
    /// return. The unit writes `code` into its syscall-return
    /// register and advances past the syscall instruction.
    #[inline]
    pub fn with_syscall_return(memory: &'a GuestMemory, received: &'a [u32], code: u64) -> Self {
        Self {
            memory,
            received,
            syscall_return: Some(code),
            register_writes: &[],
            reservations: None,
            current_tick: GuestTicks::ZERO,
            trace_per_step: false,
            outstanding_dma_tags: 0,
            list_stall_tags: 0,
            dma_queue_occupancy: 0,
            dma_barrier_tags: 0,
            dma_queue_barrier: false,
            dma_next_sequence: 0,
            oldest_mfc_transfer: None,
            inbound_mailbox: &[],
            mailbox_read: None,
            ppe_siblings: 0,
            ppe_sibling_pressure: PpeIssuePressure::NONE,
            ppe_older_sibling: false,
            time_base: 0,
            resumed: None,
            compare_fields: None,
        }
    }

    /// Variant of [`Self::with_syscall_return`] for HLE stubs that
    /// also need to write registers beyond the return register
    /// (e.g. TLS setup).
    #[inline]
    pub fn with_syscall_return_and_regs(
        memory: &'a GuestMemory,
        received: &'a [u32],
        code: u64,
        register_writes: &'a [(u8, u64)],
    ) -> Self {
        Self {
            memory,
            received,
            syscall_return: Some(code),
            register_writes,
            reservations: None,
            current_tick: GuestTicks::ZERO,
            trace_per_step: false,
            outstanding_dma_tags: 0,
            list_stall_tags: 0,
            dma_queue_occupancy: 0,
            dma_barrier_tags: 0,
            dma_queue_barrier: false,
            dma_next_sequence: 0,
            oldest_mfc_transfer: None,
            inbound_mailbox: &[],
            mailbox_read: None,
            ppe_siblings: 0,
            ppe_sibling_pressure: PpeIssuePressure::NONE,
            ppe_older_sibling: false,
            time_base: 0,
            resumed: None,
            compare_fields: None,
        }
    }

    /// Attach the stepping unit's own clock at the start of the step.
    #[inline]
    pub const fn with_current_tick(self, current_tick: GuestTicks) -> Self {
        Self {
            current_tick,
            ..self
        }
    }

    /// Attach the highest time base any unit read before this step.
    #[inline]
    pub const fn with_time_base(self, time_base: u64) -> Self {
        Self { time_base, ..self }
    }

    /// Attach the unit's resume mark; see [`Self::resumed`].
    #[inline]
    pub const fn with_resumed(self, resumed: Option<ResumeKind>) -> Self {
        Self { resumed, ..self }
    }

    /// Why a clock sync found the unit not runnable since its last step.
    ///
    /// A call that the unit made before it stopped running returns:
    ///
    /// - [`ResumeKind::Woken`]: after the wake.
    /// - [`ResumeKind::Preempted`]: after the unit gets a hardware thread.
    #[inline]
    pub const fn resumed(&self) -> Option<ResumeKind> {
        self.resumed
    }

    /// Attach the CR fields that the unit takes; see
    /// [`Self::compare_fields`].
    #[inline]
    pub const fn with_compare_fields(self, compare_fields: Option<CompareFields>) -> Self {
        Self {
            compare_fields,
            ..self
        }
    }

    /// The CR fields that compares outside the unit set before this step,
    /// such as the hypervisor's return from a hypercall.
    #[inline]
    pub const fn compare_fields(&self) -> Option<CompareFields> {
        self.compare_fields
    }

    /// Attach the committed reservation table, replacing any prior
    /// reservation view.
    #[inline]
    pub const fn with_reservations(self, table: &'a ReservationTable) -> Self {
        Self {
            reservations: Some(table),
            ..self
        }
    }

    /// Set the per-instruction trace flag.
    #[inline]
    pub const fn with_trace_per_step(self, on: bool) -> Self {
        Self {
            trace_per_step: on,
            ..self
        }
    }

    /// Tag groups with a transfer of this unit's still outstanding at the
    /// start of the step, one bit per group.
    ///
    /// A transfer stays outstanding until it leaves the DMA queue.
    #[inline]
    pub const fn with_outstanding_dma_tags(self, bits: u32) -> Self {
        Self {
            outstanding_dma_tags: bits,
            ..self
        }
    }

    /// Tag groups with a queued stall-and-notify list element of this
    /// unit's, one bit per group.
    ///
    /// The element's list stalls once the element leaves the queue.
    #[inline]
    pub const fn with_list_stall_tags(self, bits: u32) -> Self {
        Self {
            list_stall_tags: bits,
            ..self
        }
    }

    /// Number of the unit's MFC commands queued and not yet complete at
    /// the start of the step.
    #[inline]
    pub const fn with_dma_queue_occupancy(self, count: u32) -> Self {
        Self {
            dma_queue_occupancy: count,
            ..self
        }
    }

    /// The unit's queued barriers at the start of the step.
    ///
    /// `tags` and `queue_barrier` hold what [`MfcOrderingView::barrier_tags`]
    /// and [`MfcOrderingView::queue_barrier`] hold.
    #[inline]
    pub const fn with_dma_barriers(self, tags: u32, queue_barrier: bool) -> Self {
        Self {
            dma_barrier_tags: tags,
            dma_queue_barrier: queue_barrier,
            ..self
        }
    }

    /// The DMA queue's view of the unit's MFC at the start of the step:
    /// the sequence the queue gives the next command it takes, and the
    /// sequence of the oldest command still queued that moves bytes to
    /// or from the unit's local store, whoever issued it.
    #[inline]
    pub const fn with_mfc_transfer_view(self, next_sequence: u64, oldest: Option<u64>) -> Self {
        Self {
            dma_next_sequence: next_sequence,
            oldest_mfc_transfer: oldest,
            ..self
        }
    }

    /// The messages waiting in the unit's own inbound mailbox at the
    /// start of the step, oldest first.
    #[inline]
    pub const fn with_inbound_mailbox(self, messages: &'a [u32]) -> Self {
        Self {
            inbound_mailbox: messages,
            ..self
        }
    }

    /// Attach the flag [`Self::inbound_mailbox`] sets when the unit
    /// reads it.
    #[inline]
    pub const fn with_mailbox_read_flag(self, flag: &'a core::cell::Cell<bool>) -> Self {
        Self {
            mailbox_read: Some(flag),
            ..self
        }
    }

    /// The number of other PPE hardware threads runnable at the start of
    /// the step, for a unit that is one.
    #[inline]
    pub const fn with_ppe_siblings(self, count: u32) -> Self {
        Self {
            ppe_siblings: count,
            ..self
        }
    }

    /// The number of other PPE hardware threads runnable at the start of
    /// the step. Zero for a unit that is not a PPE thread.
    #[inline]
    pub const fn ppe_siblings(&self) -> u32 {
        self.ppe_siblings
    }

    /// The largest [`ExecutionUnit::ppe_issue_pressure`] of the other
    /// PPE hardware threads runnable at the start of the step.
    ///
    /// [`ExecutionUnit::ppe_issue_pressure`]: crate::ExecutionUnit::ppe_issue_pressure
    #[inline]
    pub const fn with_ppe_sibling_pressure(self, pressure: PpeIssuePressure) -> Self {
        Self {
            ppe_sibling_pressure: pressure,
            ..self
        }
    }

    /// The largest issue pressure of the other PPE hardware threads
    /// runnable at the start of the step, field by field, with the issue
    /// interval only from those that outrank this one. None for a unit
    /// that is not a PPE thread.
    #[inline]
    pub const fn ppe_sibling_pressure(&self) -> PpeIssuePressure {
        self.ppe_sibling_pressure
    }

    /// Record whether a PPE thread created before this unit is runnable
    /// at the start of the step.
    #[inline]
    pub const fn with_ppe_older_sibling(self, older: bool) -> Self {
        Self {
            ppe_older_sibling: older,
            ..self
        }
    }

    /// Whether a PPE thread created before this unit is runnable at the
    /// start of the step. False for a unit that is not a PPE thread.
    #[inline]
    pub const fn ppe_older_sibling(&self) -> bool {
        self.ppe_older_sibling
    }

    /// The messages waiting in the unit's own inbound mailbox at the
    /// start of the step, oldest first.
    #[inline]
    pub fn inbound_mailbox(&self) -> &'a [u32] {
        if let Some(flag) = self.mailbox_read {
            flag.set(true);
        }
        self.inbound_mailbox
    }

    /// Number of messages waiting in the unit's own inbound mailbox at
    /// the start of the step.
    #[inline]
    pub fn mailbox_occupancy(&self) -> u32 {
        u32::try_from(self.inbound_mailbox().len()).unwrap_or(u32::MAX)
    }

    /// Tag groups with a transfer of this unit's still outstanding.
    #[inline]
    pub const fn outstanding_dma_tags(&self) -> u32 {
        self.outstanding_dma_tags
    }

    /// Tag groups with a queued stall-and-notify list element of this
    /// unit's.
    #[inline]
    pub const fn list_stall_tags(&self) -> u32 {
        self.list_stall_tags
    }

    /// Number of this unit's MFC commands queued and not yet complete.
    #[inline]
    pub const fn dma_queue_occupancy(&self) -> u32 {
        self.dma_queue_occupancy
    }

    /// This unit's [`MfcOrderingView`] at the start of the step.
    #[inline]
    pub const fn mfc_ordering(&self) -> MfcOrderingView {
        MfcOrderingView {
            outstanding_tags: self.outstanding_dma_tags,
            barrier_tags: self.dma_barrier_tags,
            queue_barrier: self.dma_queue_barrier,
        }
    }

    /// The sequence the DMA queue gives the next command it takes.
    #[inline]
    pub const fn dma_next_sequence(&self) -> u64 {
        self.dma_next_sequence
    }

    /// The sequence of the oldest queued command that moves bytes to or
    /// from this unit's local store, whoever issued it.
    #[inline]
    pub const fn oldest_mfc_transfer(&self) -> Option<u64> {
        self.oldest_mfc_transfer
    }

    /// Committed memory view, borrowed for the step's lifetime.
    #[inline]
    pub const fn memory(&self) -> &GuestMemory {
        self.memory
    }

    /// Committed-state half of the conditional-store verdict: whether
    /// `unit` currently holds a reservation per the installed table.
    /// Returns `false` when no table was attached via
    /// [`Self::with_reservations`]. The unit's own local reservation
    /// register is the other half; `stwcx` / `putllc` succeed only
    /// when both agree.
    #[inline]
    pub fn reservation_held(&self, unit: UnitId) -> bool {
        match self.reservations {
            Some(table) => table.is_held_by(unit),
            None => false,
        }
    }

    /// Messages delivered to this unit by the runtime during the
    /// preceding commit cycle, in delivery order.
    #[inline]
    pub const fn received_messages(&self) -> &[u32] {
        self.received
    }

    /// Syscall return code from the LV2 host, if the unit's prior
    /// step yielded `YieldReason::Syscall` and the runtime serviced
    /// it immediately.
    #[inline]
    pub const fn syscall_return(&self) -> Option<u64> {
        self.syscall_return
    }

    /// Extra `(register, value)` writes accompanying a syscall return,
    /// for handlers that write registers beyond the return register.
    ///
    /// Register numbers 0 to 31 give the GPRs. [`crate::LR_WRITE`] gives
    /// LR, and [`crate::CTR_WRITE`] gives CTR.
    #[inline]
    pub const fn register_writes(&self) -> &[(u8, u64)] {
        self.register_writes
    }

    /// The stepping unit's own clock at the start of this step.
    ///
    /// A PPE batch reads it to find its next grid line. Two PPE steps
    /// that the explorer calls independent commute only while each grid
    /// line follows its own unit's clock.
    #[inline]
    pub const fn current_tick(&self) -> GuestTicks {
        self.current_tick
    }

    /// The highest time base any unit read before this step. A
    /// time-base read in this step returns no less.
    #[inline]
    pub const fn time_base(&self) -> u64 {
        self.time_base
    }

    /// Whether the runtime wants per-instruction `(pc, state_hash)`
    /// fingerprints captured this step. Units that support tracing
    /// read this and gate their `per_step_hashes` push on it; units
    /// that do not just ignore it.
    #[inline]
    pub const fn trace_per_step(&self) -> bool {
        self.trace_per_step
    }
}

#[cfg(test)]
#[path = "tests/context_tests.rs"]
mod tests;
