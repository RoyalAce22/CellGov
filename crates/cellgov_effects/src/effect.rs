//! Effect packets and the variant identifiers that validation tools use.

use crate::payload::{FaultKind, MailboxMessage, WaitTarget, WritePayload};
use cellgov_dma::{DmaRequest, InvalidMfcCommand};
use cellgov_event::UnitId;
use cellgov_mem::ByteRange;
use cellgov_sync::{MailboxId, SignalId};
use cellgov_time::GuestTicks;

/// An immutable packet for the commit pipeline.
///
/// The pipeline preserves emission order within each batch.
/// Each new variant needs a discriminant at the end of the trace kind enum.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    /// Stages a shared memory write for the batch's commit.
    SharedWriteIntent {
        /// Target byte range in the guest address space.
        range: ByteRange,
        /// Bytes to write. The length must equal `range.length()`.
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
    /// Requests a mailbox receive that can park the unit if the mailbox is empty.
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
        /// Bytes fixed at issue time.
        /// If present, the DMA completion uses them in place of the source range.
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
    /// Reports a fault raised during the step.
    /// The pipeline discards the batch when the step yields with a fault.
    FaultRaised {
        /// Fault classification.
        kind: FaultKind,
        /// Faulting unit.
        source: UnitId,
    },
    /// Records a marker in the trace without changing guest state.
    TraceMarker {
        /// Opaque marker value, recorded as-is.
        marker: u32,
        /// Emitting unit.
        source: UnitId,
    },
    /// Reserves the 128-byte line that contains `line_addr`.
    ///
    /// A new reservation replaces the unit's previous reservation.
    /// An overlapping write from another unit or an external writer clears the reservation.
    /// A DMA put that lands on the line clears it too, even the unit's own put.
    ReservationAcquire {
        /// Byte address within the line to reserve.
        line_addr: u64,
        /// Unit installing the reservation.
        source: UnitId,
    },
    /// Publishes a successful conditional atomic store.
    ///
    /// The unit checks its reservation before it emits this effect.
    /// The unit sets the instruction's status.
    /// The commit clears the unit's reservation and any other reservation that overlaps the store.
    ConditionalStore {
        /// Target range of 4, 8, or 128 bytes.
        range: ByteRange,
        /// Bytes to write. The length must equal `range.length()`.
        bytes: WritePayload,
        /// Unit whose reservation entry this commit retires.
        source: UnitId,
        /// Guest-time stamp at which the store becomes ordered.
        source_time: GuestTicks,
    },
    /// Writes an RSX label for an NV406E or NV4097 back-end semaphore release.
    ///
    /// The FIFO advance pass runs inside the commit pipeline and emits this effect without a unit id.
    /// A commit that writes the label clears any reservations that overlap the write.
    RsxLabelWrite {
        /// Byte offset into the RSX label area.
        offset: u32,
        /// Value to write in big-endian order at commit time.
        value: u32,
    },
    /// Writes one timer word for an `NV4097_GET_REPORT` record.
    ///
    /// The commit applies the write the same way it applies [`Effect::RsxLabelWrite`].
    /// The timer uses the commit's guest time. Dependency analysis counts these writes as clock reads.
    RsxReportTimerWrite {
        /// Byte offset into the RSX label area.
        offset: u32,
        /// Value to write in big-endian order at commit time.
        value: u32,
    },
    /// Changes the flip status to `WAITING` for `NV4097_FLIP_BUFFER`.
    ///
    /// The next commit boundary changes the status to `DONE`.
    /// The FIFO advance pass emits this effect as it does [`Effect::RsxLabelWrite`].
    RsxFlipRequest {
        /// Back-buffer index for observation. The flip status does not depend on this index.
        buffer_index: u8,
    },
    /// Sets driver-queue flags in the driver-info block.
    ///
    /// The FIFO advance pass emits this effect as it does [`Effect::RsxLabelWrite`] and preserves FIFO order.
    RsxDriverQueueFlags {
        /// Head slot, below the driver-queue slot count.
        slot: u8,
        /// Bits ORed into the slot's flag word.
        bits: u32,
    },
    /// Records a shared memory read for dependency analysis.
    ///
    /// The step reads from its frozen memory view before commit.
    ///
    /// - If the unit's uncommitted stores supplied the whole read, the unit emits no effect.
    /// - If the stores supplied part of the read, the unit reports its whole range.
    SharedReadIntent {
        /// Byte range read in the guest address space.
        range: ByteRange,
        /// Reading unit.
        source: UnitId,
    },
    /// Records a guest-visible clock read for dependency analysis.
    ///
    /// Dependency analysis treats a clock-reading step as dependent on every other step.
    /// Emit one packet per step that makes a guest-visible clock read.
    ClockRead {
        /// Reading unit.
        source: UnitId,
    },
    /// Removes a mailbox message that the unit read during the step.
    ///
    /// Validation checks `message` against the mailbox at commit entry, skipping one
    /// message for each earlier pop or receive attempt on that mailbox in the batch.
    /// Use [`Effect::MailboxReceiveAttempt`] if the runtime should deliver a message or park the unit.
    MailboxPop {
        /// Mailbox the message leaves.
        mailbox: MailboxId,
        /// The message the unit read.
        message: MailboxMessage,
        /// Reading unit.
        source: UnitId,
    },
    /// Queues an invalid MFC command.
    ///
    /// The command takes a command-queue slot.
    /// When the queue reaches the command, it raises an MFC exception. A
    /// translation fault behind another outstanding one stalls instead, and
    /// raises nothing.
    /// [`cellgov_dma::MfcCommandError::suspends_queues`] tells whether a
    /// raised error also suspends the queues.
    ///
    /// [CBE-Handbook p:117 s:4.3.7.1] after the first outstanding exception, the MFC gets every other translation exception as a miss and stalls the command.
    MfcInvalidCommand {
        /// The unit that queued the command.
        issuer: UnitId,
        /// The command and the check it fails.
        command: InvalidMfcCommand,
    },
    /// Writes an SPU signal-notification register in the mode that the thread configures for that register.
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
    /// Records a read from an SPU's local store, as in `sys_spu_thread_read_ls`.
    ///
    /// The syscall handler reads the data before it emits the effect.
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
