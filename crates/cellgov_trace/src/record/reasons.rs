//! Reason and kind values stored as discriminants in trace records.

use num_enum::{IntoPrimitive, TryFromPrimitive};

use super::error::DecodeError;

/// Mirror of `cellgov_exec::YieldReason` for the trace stream.
///
/// The trace bridge matches `YieldReason` variants by name.
/// These discriminants form the wire encoding.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, IntoPrimitive, TryFromPrimitive, strum::VariantArray,
)]
#[repr(u8)]
#[num_enum(error_type(name = DecodeError, constructor = DecodeError::UnknownYieldReason))]
pub enum TracedYieldReason {
    /// Unit consumed its full granted budget.
    BudgetExhausted = 0,
    /// Unit yielded for mailbox access.
    MailboxAccess = 1,
    /// Unit submitted a DMA and yielded.
    DmaSubmitted = 2,
    /// Unit yielded waiting for DMA completion.
    DmaWait = 3,
    /// Unit yielded waiting on a sync primitive.
    WaitingSync = 4,
    /// Unit yielded on a syscall.
    Syscall = 5,
    /// Unit yielded at an interrupt boundary.
    InterruptBoundary = 6,
    /// Unit yielded due to a fault.
    Fault = 7,
    /// Unit reached its terminal state.
    Finished = 8,
    /// A syscall yield with a nonzero decoded LEV.
    Hypercall = 9,
    /// Unit parked on a blocking channel whose count was zero; the
    /// stalled instruction runs again when the unit wakes.
    ChannelStall = 10,
}

/// Which piece of state a [`TraceRecord::StateHashCheckpoint`](super::TraceRecord::StateHashCheckpoint) hashes.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, IntoPrimitive, TryFromPrimitive, strum::VariantArray,
)]
#[repr(u8)]
#[num_enum(error_type(name = DecodeError, constructor = DecodeError::UnknownHashKind))]
pub enum HashCheckpointKind {
    /// Hash covers committed shared memory.
    CommittedMemory = 0,
    /// Hash covers the runnable-unit queue.
    RunnableQueue = 1,
    /// Hash covers sync-primitive state.
    SyncState = 2,
    /// Hash covers per-unit status flags.
    UnitStatus = 3,
}

/// Why a unit was blocked, as the trace records it.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, IntoPrimitive, TryFromPrimitive, strum::VariantArray,
)]
#[repr(u8)]
#[num_enum(error_type(name = DecodeError, constructor = DecodeError::UnknownBlockReason))]
pub enum TracedBlockReason {
    /// Unit blocked waiting on a sync event.
    WaitOnEvent = 0,
    /// Unit blocked because its mailbox was empty.
    MailboxEmpty = 1,
    /// SPU blocked on `MFC_RD_TAG_STAT` until a pending DMA completes.
    DmaWait = 2,
    /// SPU blocked on `SPU_WR_OUT_MBOX` until another unit reads the
    /// message waiting in its outbound mailbox.
    OutboundMailboxFull = 3,
    /// SPU blocked on a signal-notification channel until another
    /// processor writes the register.
    SignalEmpty = 4,
    /// SPU blocked on `MFC_RD_ATOMIC_STAT` with no immediate atomic
    /// command completed.
    AtomicStatusEmpty = 5,
    /// SPU blocked on `SPU_RD_EVENT_STAT` with no enabled event pending.
    EventWait = 6,
}

/// Why a unit was woken, as the trace records it.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, IntoPrimitive, TryFromPrimitive, strum::VariantArray,
)]
#[repr(u8)]
#[num_enum(error_type(name = DecodeError, constructor = DecodeError::UnknownWakeReason))]
pub enum TracedWakeReason {
    /// Unit woken by a wake effect.
    WakeEffect = 0,
    /// Unit woken by DMA completion.
    DmaCompletion = 1,
    /// Unit woken because guest time reached its timer deadline.
    Timer = 2,
}

/// Mirror of `cellgov_effects::Effect` for the trace stream.
///
/// The discriminants are part of the wire format. The trace bridge pairs variants by name.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, IntoPrimitive, TryFromPrimitive, strum::VariantArray,
)]
#[repr(u8)]
#[num_enum(error_type(name = DecodeError, constructor = DecodeError::UnknownEffectKind))]
pub enum TracedEffectKind {
    /// Shared-memory write intent.
    SharedWriteIntent = 0,
    /// Mailbox send.
    MailboxSend = 1,
    /// Mailbox receive attempt.
    MailboxReceiveAttempt = 2,
    /// DMA descriptor enqueued.
    DmaEnqueue = 3,
    /// Wait on a sync event.
    WaitOnEvent = 4,
    /// Wake another unit.
    WakeUnit = 5,
    /// Sync signal update.
    SignalUpdate = 6,
    /// Fault raised by the unit.
    FaultRaised = 7,
    /// User-emitted trace marker.
    TraceMarker = 8,
    /// `lwarx` / `ldarx` / `getllar`.
    ReservationAcquire = 9,
    /// `stwcx` / `stdcx` / `putllc` success.
    ConditionalStore = 10,
    /// NV406E or NV4097 back-end semaphore release.
    RsxLabelWrite = 11,
    /// NV4097 flip.
    RsxFlipRequest = 12,
    /// Shared-memory read intent.
    SharedReadIntent = 13,
    /// Guest-clock read.
    ClockRead = 14,
    /// Removal of a mailbox message the unit already read.
    MailboxPop = 15,
    /// An MFC command queued with a parameter the MFC refuses.
    MfcInvalidCommand = 16,
    /// A write of an SPU's signal-notification register.
    SpuSignalWrite = 17,
    /// A write into an SPU's local store by another processor.
    SpuLocalStoreWrite = 18,
    /// A read of an SPU's local store by another processor.
    SpuLocalStoreRead = 19,
    /// RSX driver-queue method's flag bits for a head slot.
    RsxDriverQueueFlags = 20,
    /// One word of an RSX report record's timer.
    RsxReportTimerWrite = 21,
}

/// Host invariant break during LV2 dispatch, mapped by the trace bridge.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, IntoPrimitive, TryFromPrimitive, strum::VariantArray,
)]
#[repr(u8)]
#[num_enum(error_type(name = DecodeError, constructor = DecodeError::UnknownInvariantBreakReason))]
pub enum TracedInvariantBreakReason {
    /// The category used for every host invariant break during dispatch.
    Unspecified = 0,
}

/// Which host mechanism produced a [`TraceRecord::HostWrite`](super::TraceRecord::HostWrite).
///
/// The runtime writes directly to guest memory, so the record names the mechanism
/// in place of a `UnitId`.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, IntoPrimitive, TryFromPrimitive, strum::VariantArray,
)]
#[repr(u8)]
#[num_enum(error_type(name = DecodeError, constructor = DecodeError::UnknownHostWriter))]
pub enum HostWriter {
    /// An LV2 handler's `SharedWriteIntent`, which lands at dispatch
    /// time instead of through the commit pipeline.
    Lv2Effect = 0,
    /// A continuation payload written through a pointer a parked
    /// caller supplied, at the point its wait resolves.
    /// [`HostWriter::SyscallOutParam`] covers the write-back inside
    /// the dispatch itself.
    WakeContinuation = 1,
    /// A DMA transfer's payload, which lands when its modeled latency
    /// window arrives.
    DmaCompletion = 2,
    /// An RSX control-register or flip-status mirror slot, a head
    /// slot's flag word in the driver-info block, or a semaphore label
    /// that a FIFO method writes.
    RsxMirror = 3,
    /// Replication of a committed write into a sibling view of the
    /// same shared mapping.
    SharedViewFanout = 4,
    /// The segment copy the runtime seeds a newly attached view with.
    SharedViewSeed = 5,
    /// A syscall out-parameter the runtime writes back at dispatch
    /// time, for a caller that never parked.
    SyscallOutParam = 6,
    /// Bytes the program driving the runtime places itself, outside
    /// every modeled mechanism.
    Placement = 7,
    /// A Raw SPU's state projected into its problem-state window: a
    /// register word or a local-store page.
    SpuProblemState = 8,
    /// A memory write a hypercall answer carries, which lands at dispatch
    /// time.
    Hypervisor = 9,
    /// A word of an RSX report record's timer, which a FIFO method
    /// writes from the guest time of the commit that lands it.
    RsxReportTimer = 10,
}

/// Mirror of `cellgov_exec::BarrierKind` for the trace stream.
///
/// The discriminants match the source enum and form the wire encoding.
/// The trace bridge pairs variants by name.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, IntoPrimitive, TryFromPrimitive, strum::VariantArray,
)]
#[repr(u8)]
#[num_enum(error_type(name = DecodeError, constructor = DecodeError::UnknownBarrierKind))]
pub enum TracedBarrierKind {
    /// PPU `sync` (L=0).
    Sync = 0,
    /// PPU `lwsync`.
    Lwsync = 1,
    /// PPU `ptesync`.
    Ptesync = 2,
    /// PPU `sync` with the reserved L value 3.
    SyncL3 = 3,
    /// PPU `eieio`.
    Eieio = 4,
    /// PPU `isync`.
    Isync = 5,
    /// SPU `sync`.
    SpuSync = 6,
    /// SPU `sync.c`.
    SpuSyncC = 7,
    /// SPU `dsync`.
    SpuDsync = 8,
    /// An MFC transfer with the fence modifier.
    MfcFence = 9,
    /// An MFC transfer with the barrier modifier.
    MfcTagBarrier = 10,
    /// The MFC `mfcsync` command.
    MfcSync = 11,
    /// The MFC `mfceieio` command.
    MfcEieio = 12,
    /// The MFC `barrier` command.
    MfcBarrier = 13,
}

/// Classifies a [`TraceRecord::SyscallEntered`](super::TraceRecord::SyscallEntered)
/// from `(lev, num, args)` before LV2 dispatch.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, IntoPrimitive, TryFromPrimitive, strum::VariantArray,
)]
#[repr(u8)]
#[num_enum(error_type(name = DecodeError, constructor = DecodeError::UnknownSyscallDisposition))]
pub enum TracedSyscallDisposition {
    /// A modeled LV2 syscall.
    Implemented = 0,
    /// The classifier recognized the number. The default unsupported handler answers.
    Unsupported = 1,
    /// An HLE trampoline for a NID with no binding.
    UnresolvedImport = 2,
    /// The classifier rejected the request shape.
    Malformed = 3,
    /// `Lv2Request::Hypercall`: nonzero LEV; only a hand-built request
    /// carries one.
    Hypercall = 4,
    /// A sleep syscall handled by the runtime. A zero interval yields immediately.
    /// A positive interval parks the caller until its guest-time deadline.
    TimerFastPath = 5,
    /// `Lv2Request::NoSuchSyscall`: `r11` is outside the LV2 syscall table.
    NoSuchSyscall = 6,
}

/// What CellGov's hypervisor did with the hypercall a
/// [`TraceRecord::HypercallEntered`](super::TraceRecord::HypercallEntered)
/// record names.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, IntoPrimitive, TryFromPrimitive, strum::VariantArray,
)]
#[repr(u8)]
#[num_enum(error_type(name = DecodeError, constructor = DecodeError::UnknownHypercallDisposition))]
pub enum TracedHypercallDisposition {
    /// A handler answered it.
    Answered = 0,
    /// The null backend refused the number and the run stops.
    Unmodelled = 1,
    /// A handler refused inputs the model does not cover, and the run
    /// stops.
    Refused = 2,
    /// The call ends the caller's partition and stops the run.
    /// The runtime emits no [`TraceRecord::HypercallReturned`](super::TraceRecord::HypercallReturned).
    PartitionShutdown = 3,
}
