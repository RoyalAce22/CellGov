//! The `Effect` enum: the vocabulary an execution unit uses to request
//! runtime-visible work.

use crate::payload::{FaultKind, MailboxMessage, WaitTarget, WritePayload};
use cellgov_dma::{DmaRequest, InvalidMfcCommand};
use cellgov_event::UnitId;
use cellgov_mem::ByteRange;
use cellgov_sync::{MailboxId, SignalId};
use cellgov_time::GuestTicks;

/// An immutable effect packet emitted by an execution unit.
///
/// Every effect-consuming crate (commit pipeline, trace, LV2) codes
/// against this variant set and its field layout. Emission order is
/// preserved end-to-end; validation, conflict resolution, fault
/// attribution, and trace reconstruction all depend on stable
/// intra-step ordering even though commit batches are atomic from the
/// guest's standpoint. The trace bridge records each variant's kind,
/// not this enum's Rust field layout; new variants require a new
/// appended trace-kind discriminant.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    /// Stage a write to globally visible memory, applied at the next
    /// epoch boundary with the rest of its batch.
    SharedWriteIntent {
        /// Target byte range in the guest address space.
        range: ByteRange,
        /// Bytes to deposit; length checked against `range.length()`
        /// at commit validation.
        bytes: WritePayload,
        /// Emitting unit.
        source: UnitId,
        /// Guest-time stamp at which this write becomes ordered.
        source_time: GuestTicks,
    },
    /// Send a message into a mailbox.
    MailboxSend {
        /// Destination mailbox.
        mailbox: MailboxId,
        /// Message word to deposit.
        message: MailboxMessage,
        /// Sending unit.
        source: UnitId,
    },
    /// Record the unit's intent to receive from a mailbox; the runtime
    /// decides block-vs-wake.
    MailboxReceiveAttempt {
        /// Mailbox to read from.
        mailbox: MailboxId,
        /// Receiving unit.
        source: UnitId,
    },
    /// Enqueue a DMA request for the runtime to model and complete.
    DmaEnqueue {
        /// The DMA request packet.
        request: DmaRequest,
        /// Bytes the command fixes when the unit issues it, such as the zeros
        /// of a zeroing storage-control command. When present, the
        /// completion writes them instead of reading the source range.
        payload: Option<Vec<u8>>,
    },
    /// Block this unit until the named event fires.
    WaitOnEvent {
        /// What the unit is waiting for.
        target: WaitTarget,
        /// Blocking unit.
        source: UnitId,
    },
    /// Wake another unit directly, outside of any sync primitive.
    WakeUnit {
        /// Unit to wake.
        target: UnitId,
        /// Unit performing the wake.
        source: UnitId,
    },
    /// OR `value` into a signal notification register at commit time.
    SignalUpdate {
        /// Target signal register.
        signal: SignalId,
        /// Bits to OR into the register.
        value: u32,
        /// Emitting unit.
        source: UnitId,
    },
    /// Raise a fault; every effect emitted in this step is discarded
    /// (including those preceding `FaultRaised` in emission order).
    FaultRaised {
        /// Fault classification.
        kind: FaultKind,
        /// Faulting unit.
        source: UnitId,
    },
    /// Drop a debug breadcrumb into the trace. No commit-pipeline
    /// side-effect.
    TraceMarker {
        /// Opaque marker value, recorded as-is.
        marker: u32,
        /// Emitting unit.
        source: UnitId,
    },
    /// Install an atomic-reservation entry for `source` on the cache
    /// line containing `line_addr`.
    ///
    /// The pipeline canonicalizes `line_addr` to a 128-byte-aligned
    /// line (low 7 bits masked); callers may pass any byte-granular
    /// address within the intended line. A second acquire from the
    /// same unit replaces any prior entry; a later committed write
    /// overlapping the reserved line clears it.
    ReservationAcquire {
        /// Byte address within the line to reserve.
        line_addr: u64,
        /// Unit installing the reservation.
        source: UnitId,
    },
    /// Success path of a conditional atomic store (`stwcx.` / `stdcx.`
    /// / `MFC_PUTLLC`).
    ///
    /// Commits `bytes` into `range` through the `SharedWriteIntent`
    /// path (including the clear sweep over other units' overlapping
    /// reservations), then retires `source`'s own reservation entry.
    /// `range.length()` must be 4, 8, or 128. Presence encodes
    /// success; on failure the unit emits nothing and sets its own
    /// CR0 EQ / atomic_status bit locally, deciding before emission
    /// via `ExecutionContext::reservation_held(source)`.
    ConditionalStore {
        /// Target byte range; width must be 4, 8, or 128.
        range: ByteRange,
        /// Bytes to deposit; length must equal `range.length()`.
        bytes: WritePayload,
        /// Unit whose reservation entry this commit retires.
        source: UnitId,
        /// Guest-time stamp at which the store becomes ordered.
        source_time: GuestTicks,
    },
    /// An NV method wrote a 32-bit value into the RSX label area
    /// (an NV406E or NV4097 back-end semaphore release).
    ///
    /// The advance pass that parses the method resolves `offset`
    /// against the RSX label base and writes the value big-endian as
    /// an RSX-mirror host write, which clears the covering
    /// reservations. A batch that carries the effect commits it
    /// through the `SharedWriteIntent` path. The effect has no
    /// `source: UnitId`: the FIFO advance pass runs inside the commit
    /// pipeline, outside every unit step.
    RsxLabelWrite {
        /// Byte offset into the RSX label area.
        offset: u32,
        /// 32-bit value; emitted big-endian at commit time.
        value: u32,
    },
    /// An `NV4097_GET_REPORT` method wrote one 32-bit word of a report
    /// record's timer into the RSX label area.
    ///
    /// The effect lands as [`Effect::RsxLabelWrite`] does. The value
    /// comes from the guest time of the commit that lands it, so the
    /// advance pass publishes the write as a report-timer host write,
    /// which dependency analysis counts as a clock read.
    RsxReportTimerWrite {
        /// Byte offset into the RSX label area.
        offset: u32,
        /// 32-bit value; emitted big-endian at commit time.
        value: u32,
    },
    /// An `NV4097_FLIP_BUFFER` method parsed by the FIFO advance
    /// pass; drives the flip-status state machine (WAITING, then
    /// DONE at the next commit boundary) with no memory side-effect.
    ///
    /// No `source: UnitId` for the same reason as
    /// [`Effect::RsxLabelWrite`].
    RsxFlipRequest {
        /// Back-buffer index recorded for observability; the state
        /// machine only tracks pending vs done.
        buffer_index: u8,
    },
    /// A driver-queue method parsed by the FIFO advance pass sets
    /// `bits` in the flag word of head slot `slot` in the driver-info
    /// block. The bits already set stay set. The advance pass that
    /// parses the method sets the bits as an RSX-mirror host write, in
    /// FIFO order with the pass's other effects.
    ///
    /// No `source: UnitId` for the same reason as
    /// [`Effect::RsxLabelWrite`].
    RsxDriverQueueFlags {
        /// Head slot, below the driver-queue slot count.
        slot: u8,
        /// Bits ORed into the slot's flag word.
        bits: u32,
    },
    /// Record that the unit read `range` out of globally visible
    /// memory during this step.
    ///
    /// The commit pipeline applies nothing for it: the bytes came
    /// from the frozen memory view the step already ran against. The
    /// packet carries the read into dependency analysis, which pairs
    /// it against another unit's write to the same bytes.
    ///
    /// Emission rules:
    ///
    /// - A read this unit satisfied out of its own uncommitted store
    ///   emits nothing.
    /// - A partly covered read reports its whole range.
    SharedReadIntent {
        /// Byte range read in the guest address space.
        range: ByteRange,
        /// Reading unit.
        source: UnitId,
    },
    /// Declares that this step read the guest clock.
    ///
    /// The commit pipeline applies nothing for it, as for
    /// [`Effect::SharedReadIntent`]. The packet carries the read into
    /// dependency analysis, where it pairs against every step: one
    /// clock advances by each step's cost, so the ticks any other unit
    /// spends decide the value this step read.
    ///
    /// Emission rules:
    ///
    /// - A read the guest can observe emits the packet.
    /// - A step emits one packet, however many times it reads the clock.
    ClockRead {
        /// Reading unit.
        source: UnitId,
    },
    /// Take the head message of a mailbox the unit has already read.
    ///
    /// The unit read `message` from its step's view of the mailbox and
    /// wrote it to its register; the commit removes that message. The
    /// commit refuses the batch when the message after the batch's
    /// earlier pops from the mailbox is not `message`, and it never
    /// delivers or parks, unlike
    /// [`Effect::MailboxReceiveAttempt`].
    MailboxPop {
        /// Mailbox the message leaves.
        mailbox: MailboxId,
        /// The message the unit read.
        message: MailboxMessage,
        /// Reading unit.
        source: UnitId,
    },
    /// Queue an MFC command whose parameters the MFC refuses.
    ///
    /// The command holds a slot in its issuer's command queue. When the
    /// queue reaches it, the issuer's queue suspends and the host gets
    /// the exception.
    MfcInvalidCommand {
        /// The unit that queued the command.
        issuer: UnitId,
        /// The command and the check it fails.
        command: InvalidMfcCommand,
    },
    /// Write one of an SPU's signal-notification registers, in the mode
    /// its thread's configuration gives that register.
    SpuSignalWrite {
        /// The SPU unit whose register takes the write.
        target: UnitId,
        /// 0 for signal-notification register 1, 1 for register 2.
        register: u8,
        /// The value written.
        value: u32,
        /// Emitting unit.
        source: UnitId,
    },
    /// Write bytes into an SPU's local store, as
    /// `sys_spu_thread_write_ls` does.
    SpuLocalStoreWrite {
        /// The SPU unit whose local store takes the write.
        target: UnitId,
        /// The local-store address of the first byte.
        lsa: u32,
        /// The bytes written, big-endian.
        bytes: Vec<u8>,
        /// Emitting unit.
        source: UnitId,
    },
    /// Record that the emitting step read an SPU's local store, as
    /// `sys_spu_thread_read_ls` does. The read already happened; the
    /// commit applies nothing.
    SpuLocalStoreRead {
        /// The SPU unit whose local store was read.
        target: UnitId,
        /// The local-store address of the first byte.
        lsa: u32,
        /// The number of bytes read.
        len: u32,
        /// Emitting unit.
        source: UnitId,
    },
}

/// Stable identity for an [`Effect`] variant used by validation tools.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum EffectKind {
    /// [`Effect::SharedWriteIntent`].
    SharedWriteIntent,
    /// [`Effect::MailboxSend`].
    MailboxSend,
    /// [`Effect::MailboxReceiveAttempt`].
    MailboxReceiveAttempt,
    /// [`Effect::DmaEnqueue`].
    DmaEnqueue,
    /// [`Effect::WaitOnEvent`].
    WaitOnEvent,
    /// [`Effect::WakeUnit`].
    WakeUnit,
    /// [`Effect::SignalUpdate`].
    SignalUpdate,
    /// [`Effect::FaultRaised`].
    FaultRaised,
    /// [`Effect::TraceMarker`].
    TraceMarker,
    /// [`Effect::ReservationAcquire`].
    ReservationAcquire,
    /// [`Effect::ConditionalStore`].
    ConditionalStore,
    /// [`Effect::RsxLabelWrite`].
    RsxLabelWrite,
    /// [`Effect::RsxFlipRequest`].
    RsxFlipRequest,
    /// [`Effect::SharedReadIntent`].
    SharedReadIntent,
    /// [`Effect::ClockRead`].
    ClockRead,
    /// [`Effect::MailboxPop`].
    MailboxPop,
    /// [`Effect::MfcInvalidCommand`].
    MfcInvalidCommand,
    /// [`Effect::SpuSignalWrite`].
    SpuSignalWrite,
    /// [`Effect::SpuLocalStoreWrite`].
    SpuLocalStoreWrite,
    /// [`Effect::SpuLocalStoreRead`].
    SpuLocalStoreRead,
    /// [`Effect::RsxDriverQueueFlags`].
    RsxDriverQueueFlags,
    /// [`Effect::RsxReportTimerWrite`].
    RsxReportTimerWrite,
}

impl Effect {
    /// Identifies this effect for validation tools.
    pub fn kind(&self) -> EffectKind {
        match self {
            Self::SharedWriteIntent { .. } => EffectKind::SharedWriteIntent,
            Self::MailboxSend { .. } => EffectKind::MailboxSend,
            Self::MailboxReceiveAttempt { .. } => EffectKind::MailboxReceiveAttempt,
            Self::DmaEnqueue { .. } => EffectKind::DmaEnqueue,
            Self::WaitOnEvent { .. } => EffectKind::WaitOnEvent,
            Self::WakeUnit { .. } => EffectKind::WakeUnit,
            Self::SignalUpdate { .. } => EffectKind::SignalUpdate,
            Self::FaultRaised { .. } => EffectKind::FaultRaised,
            Self::TraceMarker { .. } => EffectKind::TraceMarker,
            Self::ReservationAcquire { .. } => EffectKind::ReservationAcquire,
            Self::ConditionalStore { .. } => EffectKind::ConditionalStore,
            Self::RsxLabelWrite { .. } => EffectKind::RsxLabelWrite,
            Self::RsxFlipRequest { .. } => EffectKind::RsxFlipRequest,
            Self::SharedReadIntent { .. } => EffectKind::SharedReadIntent,
            Self::ClockRead { .. } => EffectKind::ClockRead,
            Self::MailboxPop { .. } => EffectKind::MailboxPop,
            Self::MfcInvalidCommand { .. } => EffectKind::MfcInvalidCommand,
            Self::SpuSignalWrite { .. } => EffectKind::SpuSignalWrite,
            Self::SpuLocalStoreWrite { .. } => EffectKind::SpuLocalStoreWrite,
            Self::SpuLocalStoreRead { .. } => EffectKind::SpuLocalStoreRead,
            Self::RsxDriverQueueFlags { .. } => EffectKind::RsxDriverQueueFlags,
            Self::RsxReportTimerWrite { .. } => EffectKind::RsxReportTimerWrite,
        }
    }

    /// Stage a write of `bytes` into `range`.
    #[inline]
    pub fn shared_write(
        range: ByteRange,
        bytes: WritePayload,
        source: UnitId,
        source_time: GuestTicks,
    ) -> Self {
        Self::SharedWriteIntent {
            range,
            bytes,
            source,
            source_time,
        }
    }
}

#[cfg(test)]
#[path = "tests/effect_tests.rs"]
mod tests;
