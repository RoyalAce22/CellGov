//! Validates, stages, and applies one unit's effects at each commit boundary.
//!
//! A fault yield or a validation failure discards the whole batch.
//! Successful writes become visible together, including copies in sibling
//! views of shared memory. A `SharedWriteIntent` spares its emitter's
//! reservation and clears other overlapping reservations. RSX label and
//! report writes clear all overlapping reservations.

use crate::registry::UnitRegistry;
use cellgov_dma::{DmaCompletion, DmaDirection, DmaLatencyModel, DmaQueue, DmaRequest};
use cellgov_effects::Effect;
use cellgov_event::UnitId;
use cellgov_exec::{ExecutionStepResult, UnitStatus, YieldReason};
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory, MemError, StagedWrite, StagingMemory};
use cellgov_sync::{
    MailboxId, MailboxRegistry, ReservationTable, ReservedLine, SignalId, SignalRegistry,
};
use cellgov_time::GuestTicks;

/// Queues a transfer issued at `now`, subject to fence and barrier ordering
/// and to the order of the elements of a list.
///
/// A put from local store without inline bytes reads the bytes of each bus
/// request when that request lands. An intervening store can affect only
/// unread bytes. The MFC limits bus requests to 128 bytes
/// [Kistler2006 p:16 s:DMA flow].
/// See the `spu_put_source_progress` and `spu_putb_source_progress` captures.
pub(crate) fn queue_transfer(
    queue: &mut DmaQueue,
    latency: &dyn DmaLatencyModel,
    now: GuestTicks,
    request: &cellgov_dma::DmaRequest,
    payload: Option<Vec<u8>>,
) {
    if payload.is_none() {
        queue_transfer_parts(queue, latency, now, request, &[*request]);
        return;
    }
    let (_, completion_time) = transfer_times(queue, latency, now, request);
    queue.enqueue(DmaCompletion::new(*request, completion_time), payload);
}

/// Queues the transfer `request` as its `parts`, front to back, in the
/// time that [`queue_transfer`] gives the whole transfer.
///
/// The parts of a get land together, at the end of that time.
pub(crate) fn queue_transfer_parts(
    queue: &mut DmaQueue,
    latency: &dyn DmaLatencyModel,
    now: GuestTicks,
    request: &DmaRequest,
    parts: &[DmaRequest],
) {
    use cellgov_ps3_abi::hw::spu::MFC_BUS_REQUEST_BYTES;
    let (floor, completion_time) = transfer_times(queue, latency, now, request);
    let len = request.length();
    if !request.local_store_source() || len <= MFC_BUS_REQUEST_BYTES {
        for part in parts {
            let part = part.as_queue_entry();
            queue.enqueue(DmaCompletion::new(part, completion_time), None);
        }
        return;
    }
    let span = completion_time.raw().saturating_sub(now.raw());
    let mut before = 0;
    for part in parts {
        let requests = part.as_queue_entry().bus_requests(MFC_BUS_REQUEST_BYTES);
        for (end, line) in requests {
            let end = before + end;
            let at = if end == len {
                completion_time
            } else {
                GuestTicks::new(now.raw() + (span * end).div_ceil(len)).max(floor)
            };
            queue.enqueue(DmaCompletion::new(line, at), None);
        }
        before += part.length();
    }
}

/// Queues the transfer whose first part is `request` with `payload`. Takes
/// its other parts from the front of `rest`.
///
/// The parts together take the time of the whole transfer, as
/// [`queue_transfer_parts`] gives it. Parts with inline bytes land together
/// at the end of that time.
fn queue_split_transfer(
    ctx: &mut CommitContext<'_>,
    request: &DmaRequest,
    payload: &Option<Vec<u8>>,
    rest: &mut core::slice::Iter<'_, Effect>,
) {
    let (mut parts, mut payloads) = (vec![*request], vec![payload.clone()]);
    while parts.last().is_some_and(|part| part.part_follows()) {
        let Some(Effect::DmaEnqueue { request, payload }) = rest.as_slice().first() else {
            debug_assert!(false, "{request:?} has no next part");
            break;
        };
        rest.next();
        parts.push(*request);
        payloads.push(payload.clone());
    }
    let whole = DmaRequest::whole_of(&parts);
    debug_assert!(whole.is_some(), "the parts give no transfer: {parts:?}");
    let whole = whole.unwrap_or(*request);
    debug_assert!(
        {
            let main = parts.iter().map(|part| match part.direction() {
                DmaDirection::Get => part.source(),
                DmaDirection::Put => part.destination(),
            });
            whole.placed_in(&main.collect::<Vec<_>>()).as_ref() == Some(&parts)
        },
        "the parts are not one transfer, so their issuer put another between them: {parts:?}"
    );
    let (queue, latency, now) = (&mut *ctx.dma_queue, ctx.dma_latency, ctx.now);
    if payload.is_none() {
        queue_transfer_parts(queue, latency, now, &whole, &parts);
        return;
    }
    let (_, completion_time) = transfer_times(queue, latency, now, &whole);
    for (part, payload) in parts.into_iter().zip(payloads) {
        let part = DmaCompletion::new(part.as_queue_entry(), completion_time);
        queue.enqueue(part, payload);
    }
}

/// The earliest time that the ordering gives `request`, and the time at
/// which it completes.
fn transfer_times(
    queue: &DmaQueue,
    latency: &dyn DmaLatencyModel,
    now: GuestTicks,
    request: &DmaRequest,
) -> (GuestTicks, GuestTicks) {
    let floor = queue.ordering_floor(request);
    // A latency model can give an element of no bytes a time ahead of the
    // element before it.
    let completion_time = latency
        .completion_time(request, now, queue)
        .max(floor)
        .max(queue.list_floor(request));
    (floor, completion_time)
}

/// Queue `command`, which the MFC refuses, for `issuer` at `now`.
///
/// The queue reaches the command where a transfer issued now would
/// complete, in queue order with the issuer's other commands.
pub(crate) fn queue_refused(
    queue: &mut DmaQueue,
    latency: &dyn DmaLatencyModel,
    now: GuestTicks,
    issuer: UnitId,
    command: cellgov_dma::InvalidMfcCommand,
) {
    let time = latency
        .invalid_command_time(now, queue)
        .max(queue.issuer_latest_completion(issuer));
    queue.enqueue_invalid(time, issuer, command);
}

/// Why a commit batch could not be applied.
///
/// `EnumCount` publishes the variant count for the sweep that stands
/// one refusal in for every shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error, strum::EnumCount)]
pub enum CommitError {
    /// A `SharedWriteIntent` payload length did not match its range length.
    #[error("effect[{effect_index}]: write payload length disagrees with range")]
    PayloadLengthMismatch {
        /// Index of the offending effect within the batch.
        effect_index: usize,
    },
    /// A `SharedWriteIntent` target range escapes any registered region.
    #[error("effect[{effect_index}]: write target escapes regions")]
    OutOfRange {
        /// Index of the offending effect within the batch.
        effect_index: usize,
    },
    /// A `MailboxSend` or `MailboxReceiveAttempt` targeted an unregistered mailbox.
    #[error("effect[{effect_index}]: unknown mailbox {mailbox}")]
    UnknownMailbox {
        /// Index of the offending effect within the batch.
        effect_index: usize,
        /// Mailbox id that was not found in the registry.
        mailbox: MailboxId,
    },
    /// A `MailboxPop` names a message that is not the one at its place
    /// in the mailbox: the unit read a view the batch does not match.
    #[error("effect[{effect_index}]: mailbox {mailbox} pop does not match its message")]
    MailboxPopMismatch {
        /// Index of the offending effect within the batch.
        effect_index: usize,
        /// Mailbox the pop named.
        mailbox: MailboxId,
    },
    /// A `SignalUpdate` targeted an unregistered signal.
    #[error("effect[{effect_index}]: unknown signal {signal}")]
    UnknownSignal {
        /// Index of the offending effect within the batch.
        effect_index: usize,
        /// Signal id that was not found in the registry.
        signal: SignalId,
    },
    /// A `WakeUnit` targeted an unregistered unit.
    #[error("effect[{effect_index}]: unknown wake target unit {}", target.raw())]
    UnknownWakeTarget {
        /// Index of the offending effect within the batch.
        effect_index: usize,
        /// Target unit id that was not found in the registry.
        target: UnitId,
    },
    /// A source-side effect named an unregistered unit; rejecting keeps
    /// the reservation table and pending-receive inbox registry-consistent.
    #[error("effect[{effect_index}]: unknown source unit {}", source_unit.raw())]
    UnknownSourceUnit {
        /// Index of the offending effect within the batch.
        effect_index: usize,
        /// Source unit id that was not found in the registry.
        source_unit: UnitId,
    },
    /// An inline DMA payload has a different length than its destination.
    #[error("effect[{effect_index}]: DMA payload length disagrees with the destination")]
    DmaPayloadLengthMismatch {
        /// Index of the offending effect within the batch.
        effect_index: usize,
    },
    /// A DMA get carries an inline payload instead of reading at completion.
    #[error("effect[{effect_index}]: DMA get carries an inline payload")]
    DmaGetWithPayload {
        /// Index of the offending effect within the batch.
        effect_index: usize,
    },
    /// The memory layer rejected the drain (permissions, or a
    /// pre-validation/drain disagreement on containment).
    #[error("memory: {0}")]
    Memory(#[source] MemError),
    /// The step is not the one the runtime ran last, or a commit already
    /// closed it.
    ///
    /// The runtime commits nothing, so guest state and the epoch are
    /// unchanged.
    #[error("the step is not the runtime's uncommitted last step")]
    StaleStep,
    /// A commit with no step token came before any step ran, or after a
    /// restore to before the first one.
    ///
    /// No unit is there to attribute the batch to, so the runtime
    /// commits nothing.
    #[error("no step has run, so the commit has no unit to attribute")]
    NoStep,
}

/// Summary of what a commit pass accomplished.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CommitOutcome {
    /// Includes `RsxLabelWrite` and `RsxReportTimerWrite` (each staged
    /// as a 4-byte BE store).
    pub writes_committed: usize,
    /// Number of `MailboxSend` effects committed.
    pub mailbox_sends_committed: usize,
    /// Number of `SignalUpdate` effects committed.
    pub signal_updates_committed: usize,
    /// Number of `MailboxReceiveAttempt` effects that delivered a message
    /// and `MailboxPop` effects that took one.
    pub mailbox_receives_committed: usize,
    /// Number of `MailboxReceiveAttempt` effects that blocked on an empty mailbox.
    pub mailbox_receives_blocked: usize,
    /// Number of `DmaEnqueue` and `MfcInvalidCommand` effects committed
    /// onto the DMA queue.
    pub dma_enqueued: usize,
    /// Number of `WakeUnit` effects committed.
    pub wakes_committed: usize,
    /// Number of `WaitOnEvent` effects committed.
    pub waits_committed: usize,
    /// DMA completions that fired at this boundary. Always zero from
    /// [`CommitPipeline::process`]; the runtime fills it during `commit_step`.
    pub dma_completions_fired: usize,
    /// `ReservationAcquire`s that installed or replaced an entry.
    ///
    /// A second acquire on the same unit counts here and in
    /// `reservations_cleared`, and the table size does not change.
    pub reservation_acquires_committed: usize,
    /// Number of `ConditionalStore` effects committed.
    pub conditional_stores_committed: usize,
    /// `ConditionalStore`s that reached apply without a prior reservation
    /// for the emitter. Non-zero indicates an emitter-side LL/SC pre-check
    /// skip or ordering bug.
    pub conditional_stores_without_prior_reservation: usize,
    /// Reservation-table entries dropped during this commit, from:
    ///
    /// - the `SharedWriteIntent` clear sweep;
    /// - the `ConditionalStore` emitter-entry drop and cross-unit sweep;
    /// - an `RsxLabelWrite`'s or `RsxReportTimerWrite`'s sweep over its
    ///   four bytes;
    /// - a `ReservationAcquire` that replaces a prior entry on the same
    ///   unit.
    pub reservations_cleared: usize,
    /// Effects the validation pass staged nothing for: `FaultRaised`,
    /// `TraceMarker`, `RsxFlipRequest`, `SharedReadIntent` and
    /// `ClockRead`.
    ///
    /// The apply pass still acts on `RsxFlipRequest`.
    pub effects_deferred: usize,
    /// `true` if the step faulted and the whole batch was discarded.
    pub fault_discarded: bool,
    /// Equals `effects.len()` when `fault_discarded`, else zero;
    /// per-kind detail lives in the trace stream.
    pub effects_discarded_on_fault: usize,
    /// Units transitioned to `Blocked` during this commit, with the reason.
    pub blocked_units: Vec<(UnitId, BlockReason)>,
    /// Excludes DMA-completion wakes.
    pub woken_units: Vec<UnitId>,
}

/// Why the commit pipeline blocked a unit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockReason {
    /// `MailboxReceiveAttempt` on an empty mailbox.
    MailboxEmpty,
    /// `WaitOnEvent` effect.
    WaitOnEvent,
    /// SPU `MFC_RD_TAG_STAT` yielded with the masked tags not yet
    /// complete; runtime parks the unit until a DMA completion takes
    /// the missing transfer off the queue and wakes the issuer.
    DmaWait,
    /// SPU `SPU_WR_OUT_MBOX` found its outbound mailbox full; runtime
    /// parks the unit until another unit reads the waiting message.
    OutboundMailboxFull,
    /// SPU `SPU_RD_SIG_NOTIFY_1` or `_2` found no signal; runtime parks
    /// the unit until another processor writes the register.
    SignalEmpty,
    /// SPU `MFC_RD_ATOMIC_STAT` found no status; only an immediate atomic
    /// command of the unit itself gives it one, so the park does not end.
    AtomicStatusEmpty,
    /// SPU `SPU_RD_EVENT_STAT` found no enabled event; runtime parks the
    /// unit until an event source fires.
    EventWait,
}

/// Mutable references to every subsystem the commit pipeline touches.
pub struct CommitContext<'a> {
    /// Address-space id of [`Self::memory`].
    pub space: u32,
    /// Guest memory the staged writes drain into.
    pub memory: &'a mut GuestMemory,
    /// Unit registry queried for source/target validation and status overrides.
    pub units: &'a mut UnitRegistry,
    /// Mailbox registry for send and receive-attempt effects.
    pub mailboxes: &'a mut MailboxRegistry,
    /// Signal registry for signal-update effects.
    pub signals: &'a mut SignalRegistry,
    /// DMA queue that enqueued completions are appended to.
    pub dma_queue: &'a mut DmaQueue,
    /// Latency model used to compute DMA completion times.
    pub dma_latency: &'a dyn DmaLatencyModel,
    /// Current guest time used as the base for DMA latency calculations.
    pub now: GuestTicks,
    /// Reservation table mutated by LL/SC and clear-sweep paths.
    pub reservations: &'a mut ReservationTable,
    /// Zero means GCM is not initialised; `RsxLabelWrite` and
    /// `RsxReportTimerWrite` each commit as a 4-byte big-endian store at
    /// `rsx_label_base + offset`.
    ///
    /// The guard on the label area's extent runs only once a base
    /// exists.
    pub rsx_label_base: u32,
    /// Write-only from this pipeline.
    pub rsx_flip: &'a mut crate::rsx::flip::RsxFlipState,
    /// Count of `RsxLabelWrite` and `RsxReportTimerWrite` effects that
    /// reach the label-area check.
    pub rsx_label_writes_committed: &'a mut u64,
    /// The debug observer that `CommitPipeline::land` reports each
    /// drained write to.
    pub tap: Option<&'a mut (dyn crate::runtime::RuntimeTap + 'static)>,
}

/// The commit pipeline.
#[derive(Debug, Default, Clone)]
pub struct CommitPipeline {}

impl CommitPipeline {
    /// Construct an empty commit pipeline.
    #[inline]
    pub fn new() -> Self {
        Self::default()
    }

    /// Process the effects produced by a single unit step.
    ///
    /// Validation runs over every effect first; the staged memory writes
    /// drain as one atomic operation before the pipeline touches any
    /// other subsystem. See the module docs for the full contract.
    ///
    /// # Errors
    ///
    /// Returns `CommitError` on validation failure or memory-drain
    /// rejection; the batch commits nothing on error.
    pub fn process(
        &mut self,
        result: &ExecutionStepResult,
        effects: &[Effect],
        ctx: &mut CommitContext<'_>,
    ) -> Result<CommitOutcome, CommitError> {
        match Self::validate(result, effects, ctx, false) {
            Validated::Done(outcome) => outcome,
            Validated::Staged(batch) => Self::land(batch, &[], effects, ctx),
        }
    }

    /// The first half of [`Self::process`]: check each effect of the
    /// batch and stage its memory writes. Nothing lands.
    ///
    /// The batch ends here when the step faulted, when it has no
    /// effects, or when an effect is refused. With `record_shared` set,
    /// the staged batch also keeps the stage index of each write that
    /// [`fanout_source`] names; otherwise validation allocates no index
    /// list.
    pub(crate) fn validate(
        result: &ExecutionStepResult,
        effects: &[Effect],
        ctx: &mut CommitContext<'_>,
        record_shared: bool,
    ) -> Validated {
        if result.yield_reason == YieldReason::Fault {
            return Validated::Done(Ok(CommitOutcome {
                fault_discarded: true,
                effects_discarded_on_fault: effects.len(),
                ..CommitOutcome::default()
            }));
        }

        if effects.is_empty() {
            return Validated::Done(Ok(CommitOutcome::default()));
        }

        let mut batch = StagedBatch {
            staging: StagingMemory::new(),
            shared_stages: record_shared.then(Vec::new),
            outcome: CommitOutcome::default(),
        };
        match validate_batch(result, effects, ctx, &mut batch) {
            Ok(()) => Validated::Staged(batch),
            Err(e) => Validated::Done(Err(e)),
        }
    }

    /// The second half of [`Self::process`]: drain the staged writes of
    /// `batch`, then apply every other effect of `effects`.
    ///
    /// The drain lands the writes of `aliases[i]` together with the staged
    /// write at index `i` ([`StagingMemory::drain_with_aliases_observed`]).
    /// The tap gets each write and each alias where it lands. `effects` is
    /// the batch that [`Self::validate`] staged `batch` from, and `ctx`
    /// targets the same space.
    pub(crate) fn land(
        mut batch: StagedBatch,
        aliases: &[Vec<StagedWrite>],
        effects: &[Effect],
        ctx: &mut CommitContext<'_>,
    ) -> Result<CommitOutcome, CommitError> {
        // The drain is the one fallible operation in the apply pass, and
        // it validates the whole batch before it applies a write, so the
        // observer sees no write from a refused batch. A refused drain
        // leaves the buffer populated; the batch's drop clears it.
        let tap = &mut ctx.tap;
        batch
            .staging
            .drain_with_aliases_observed(ctx.memory, aliases, |range, bytes| {
                if let Some(tap) = tap.as_deref_mut() {
                    tap.write(ctx.space, range.start().raw(), bytes);
                }
            })
            .map_err(CommitError::Memory)?;
        let mut outcome = std::mem::take(&mut batch.outcome);
        apply_batch(effects, ctx, &mut outcome);
        Ok(outcome)
    }
}

/// What [`CommitPipeline::validate`] leaves of a batch.
pub(crate) enum Validated {
    /// The batch needs no drain. Its outcome or its refusal is final.
    Done(Result<CommitOutcome, CommitError>),
    /// Every effect passed its check, and the memory writes are staged.
    Staged(StagedBatch),
}

/// A batch whose effects passed validation. Its memory writes sit in
/// staging and have not landed.
///
/// Dropping a batch before [`CommitPipeline::land`] lands nothing.
pub(crate) struct StagedBatch {
    staging: StagingMemory,
    shared_stages: Option<Vec<usize>>,
    outcome: CommitOutcome,
}

impl StagedBatch {
    /// The stage index of each write that [`fanout_source`] names, in
    /// ascending order, or `None` when [`CommitPipeline::validate`] did
    /// not record them.
    pub(crate) fn shared_stages(&self) -> Option<&[usize]> {
        self.shared_stages.as_deref()
    }

    /// The count of stage indexes the batch records.
    fn shared_count(&self) -> usize {
        self.shared_stages.as_ref().map_or(0, Vec::len)
    }

    /// The staged writes, in stage order.
    pub(crate) fn writes(&self) -> &[StagedWrite] {
        self.staging.writes()
    }

    /// Judges the drain of [`CommitPipeline::land`] with `aliases`.
    /// Nothing lands.
    pub(crate) fn check_drain_with_aliases(
        &self,
        memory: &GuestMemory,
        aliases: &[Vec<StagedWrite>],
    ) -> Result<(), MemError> {
        self.staging.check_drain_with_aliases(memory, aliases)
    }

    fn stage(&mut self, range: ByteRange, bytes: &[u8]) {
        self.staging.stage(StagedWrite::new(range, bytes));
    }

    /// As [`Self::stage`] for a write that [`fanout_source`] names, whose
    /// stage index the batch records when it records any.
    fn stage_shared(&mut self, range: ByteRange, bytes: &[u8]) {
        if let Some(stages) = &mut self.shared_stages {
            stages.push(self.staging.writes().len());
        }
        self.stage(range, bytes);
    }
}

impl Drop for StagedBatch {
    fn drop(&mut self) {
        // `StagingMemory`'s Drop debug-asserts an empty buffer, and a
        // batch that does not land must leave nothing staged.
        self.staging.clear();
    }
}

/// The validation pass: check each effect of the batch in order, stage
/// its memory writes into `batch`, and count what it validates into the
/// batch's outcome.
///
/// The first refused effect ends the pass; dropping `batch` clears it.
fn validate_batch(
    result: &ExecutionStepResult,
    effects: &[Effect],
    ctx: &mut CommitContext<'_>,
    batch: &mut StagedBatch,
) -> Result<(), CommitError> {
    // Pops this batch takes from each mailbox so far; the next pop
    // from the same mailbox names the message after them.
    let mut pops: Vec<(MailboxId, usize)> = Vec::new();
    for (idx, effect) in effects.iter().enumerate() {
        let shared_before = batch.shared_count();
        match effect {
            Effect::SharedWriteIntent { range, bytes, .. } => {
                check_write_target(ctx.memory, range, bytes.len(), idx)?;
                batch.stage_shared(*range, bytes.bytes());
                batch.outcome.writes_committed += 1;
            }
            Effect::MailboxSend { mailbox, .. } => {
                require_mailbox(ctx.mailboxes, *mailbox, idx)?;
                batch.outcome.mailbox_sends_committed += 1;
            }
            Effect::MailboxReceiveAttempt {
                mailbox, source, ..
            } => {
                require_mailbox(ctx.mailboxes, *mailbox, idx)?;
                require_unit(ctx.units, *source, idx)?;
                // An attempt takes the next message when there is one, so
                // a later pop names the message after it.
                *pop_slot(&mut pops, *mailbox) += 1;
            }
            Effect::MailboxPop {
                mailbox,
                message,
                source,
            } => {
                let Some(queue) = ctx.mailboxes.get(*mailbox) else {
                    return Err(CommitError::UnknownMailbox {
                        effect_index: idx,
                        mailbox: *mailbox,
                    });
                };
                require_unit(ctx.units, *source, idx)?;
                let taken = pop_slot(&mut pops, *mailbox);
                if queue.iter().nth(*taken) != Some(&message.raw()) {
                    return Err(CommitError::MailboxPopMismatch {
                        effect_index: idx,
                        mailbox: *mailbox,
                    });
                }
                *taken += 1;
            }
            Effect::SignalUpdate { signal, .. } => {
                if ctx.signals.get(*signal).is_none() {
                    return Err(CommitError::UnknownSignal {
                        effect_index: idx,
                        signal: *signal,
                    });
                }
                batch.outcome.signal_updates_committed += 1;
            }
            Effect::DmaEnqueue { request, payload } => {
                validate_dma_enqueue(ctx.units, request, payload.as_deref(), idx)?;
                batch.outcome.dma_enqueued += 1;
            }
            Effect::MfcInvalidCommand { issuer, .. } => {
                require_unit(ctx.units, *issuer, idx)?;
                batch.outcome.dma_enqueued += 1;
            }
            Effect::WakeUnit { target, .. } => {
                if ctx.units.get(*target).is_none() {
                    return Err(CommitError::UnknownWakeTarget {
                        effect_index: idx,
                        target: *target,
                    });
                }
                batch.outcome.wakes_committed += 1;
            }
            Effect::WaitOnEvent { source, .. } => {
                require_unit(ctx.units, *source, idx)?;
                batch.outcome.waits_committed += 1;
            }
            Effect::ConditionalStore {
                range,
                bytes,
                source,
                ..
            } => {
                check_write_target(ctx.memory, range, bytes.len(), idx)?;
                require_unit(ctx.units, *source, idx)?;
                batch.stage(*range, bytes.bytes());
                batch.outcome.conditional_stores_committed += 1;
            }
            Effect::ReservationAcquire { source, .. } => {
                require_unit(ctx.units, *source, idx)?;
            }
            Effect::RsxLabelWrite { offset, value }
            | Effect::RsxReportTimerWrite { offset, value } => {
                let range = validate_rsx_label_write(ctx, *offset, idx)?;
                batch.stage_shared(range, &value.to_be_bytes());
                batch.outcome.writes_committed += 1;
            }
            Effect::FaultRaised { kind, source } => {
                // The discard runs off `YieldReason::Fault`, which
                // returned in `process`, so an emitter that reaches here
                // raised a fault without yielding one.
                debug_assert!(
                    result.yield_reason == YieldReason::Fault,
                    "FaultRaised({kind:?}) from unit {} in a batch that yielded {:?}; \
                     the discard contract is driven by the yield reason, so the batch \
                     commits instead",
                    source.raw(),
                    result.yield_reason,
                );
                batch.outcome.effects_deferred += 1;
            }
            _ => {
                batch.outcome.effects_deferred += 1;
            }
        }
        // The shared-view fanout lands the siblings of the writes that
        // `fanout_source` names, so those are the writes staged with a
        // recorded stage.
        debug_assert!(
            batch.shared_stages().is_none()
                || (batch.shared_count() > shared_before)
                    == fanout_source(effect, ctx.rsx_label_base).is_range(),
            "validate_batch and fanout_source disagree on {effect:?}"
        );
    }
    Ok(())
}

/// The apply pass, after the drain: act on each effect of the batch in
/// order and count the outcomes into `outcome`.
fn apply_batch(effects: &[Effect], ctx: &mut CommitContext<'_>, outcome: &mut CommitOutcome) {
    let mut rest = effects.iter();
    while let Some(effect) = rest.next() {
        match effect {
            Effect::MailboxSend {
                mailbox, message, ..
            } => {
                // force_send: PPE-overrun semantics
                // [CBE-Handbook p:541 s:19.6.6.2].
                ctx.mailboxes
                    .get_mut(*mailbox)
                    .expect("pre-validated mailbox id")
                    .force_send(message.raw());
            }
            Effect::SignalUpdate { signal, value, .. } => {
                ctx.signals
                    .get_mut(*signal)
                    .expect("pre-validated signal id")
                    .or_in(*value);
            }
            Effect::DmaEnqueue { request, payload } if request.part_follows() => {
                queue_split_transfer(ctx, request, payload, &mut rest);
            }
            Effect::DmaEnqueue { request, payload } => {
                queue_transfer(
                    ctx.dma_queue,
                    ctx.dma_latency,
                    ctx.now,
                    request,
                    payload.clone(),
                );
            }
            Effect::MailboxReceiveAttempt {
                mailbox, source, ..
            } => {
                let received = ctx
                    .mailboxes
                    .get_mut(*mailbox)
                    .expect("pre-validated mailbox id")
                    .try_receive();
                match received {
                    Some(msg) => {
                        ctx.units.push_receive(*source, msg);
                        outcome.mailbox_receives_committed += 1;
                    }
                    None => {
                        ctx.units.set_status_override(*source, UnitStatus::Blocked);
                        outcome
                            .blocked_units
                            .push((*source, BlockReason::MailboxEmpty));
                        outcome.mailbox_receives_blocked += 1;
                    }
                }
            }
            Effect::MfcInvalidCommand { issuer, command } => {
                queue_refused(ctx.dma_queue, ctx.dma_latency, ctx.now, *issuer, *command);
            }
            Effect::MailboxPop {
                mailbox, message, ..
            } => {
                let taken = ctx
                    .mailboxes
                    .get_mut(*mailbox)
                    .expect("pre-validated mailbox id")
                    .try_receive();
                // Validation read the mailbox before this batch's sends; a
                // send into a full mailbox in the same batch would drop
                // the message the pop names.
                debug_assert_eq!(
                    taken,
                    Some(message.raw()),
                    "MailboxPop took a message other than the one it names"
                );
                outcome.mailbox_receives_committed += 1;
            }
            Effect::WakeUnit { target, .. } => {
                ctx.units.set_status_override(*target, UnitStatus::Runnable);
                outcome.woken_units.push(*target);
            }
            Effect::WaitOnEvent { source, .. } => {
                ctx.units.set_status_override(*source, UnitStatus::Blocked);
                outcome
                    .blocked_units
                    .push((*source, BlockReason::WaitOnEvent));
            }
            Effect::SharedWriteIntent { range, source, .. } => {
                // Emitter's own reservation preserved: PPC invalidates
                // only on stores from another processor
                // [PPC-Book2 p:10 s:1.7.3.1].
                outcome.reservations_cleared += ctx.reservations.clear_covering(
                    range.start().raw(),
                    range.length(),
                    Some(*source),
                );
            }
            Effect::ReservationAcquire { line_addr, source } => {
                // Canonicalize to 128-byte line at insert; callers may
                // pass a raw EA. A clobbered prior entry on the same unit
                // is counted as cleared.
                let prior = ctx
                    .reservations
                    .insert_or_replace(*source, ReservedLine::containing(*line_addr));
                if prior.is_some() {
                    outcome.reservations_cleared += 1;
                }
                outcome.reservation_acquires_committed += 1;
            }
            Effect::ConditionalStore { range, source, .. } => {
                // The emitter's own entry goes first, so the cross-unit
                // sweep below cannot double-count it.
                if ctx.reservations.remove_if_present(*source).is_some() {
                    outcome.reservations_cleared += 1;
                } else {
                    outcome.conditional_stores_without_prior_reservation += 1;
                }
                outcome.reservations_cleared +=
                    ctx.reservations
                        .clear_covering(range.start().raw(), range.length(), None);
            }
            Effect::RsxLabelWrite { offset, .. } | Effect::RsxReportTimerWrite { offset, .. } => {
                // The RSX is a bus master with no `UnitId`, so no entry is
                // exempt: every reservation covering the four bytes it
                // lands on is dropped.
                // [PPC-Book2 p:10 s:1.7.3.1] a store by some other
                // mechanism into the granule loses the reservation.
                let start = (ctx.rsx_label_base as u64).wrapping_add(*offset as u64);
                outcome.reservations_cleared += ctx.reservations.clear_covering(start, 4, None);
            }
            Effect::RsxFlipRequest { buffer_index } => {
                ctx.rsx_flip.request_flip(*buffer_index);
            }
            _ => {}
        }
    }
}

/// Refuse effect `idx` when `source` names no registered unit.
fn require_unit(units: &UnitRegistry, source: UnitId, idx: usize) -> Result<(), CommitError> {
    if units.get(source).is_none() {
        return Err(CommitError::UnknownSourceUnit {
            effect_index: idx,
            source_unit: source,
        });
    }
    Ok(())
}

/// Refuse effect `idx` when `mailbox` names no registered mailbox.
fn require_mailbox(
    mailboxes: &MailboxRegistry,
    mailbox: MailboxId,
    idx: usize,
) -> Result<(), CommitError> {
    if mailboxes.get(mailbox).is_none() {
        return Err(CommitError::UnknownMailbox {
            effect_index: idx,
            mailbox,
        });
    }
    Ok(())
}

/// Refuse a write of `len` bytes over `range` that memory cannot take.
///
/// The check refuses the write when:
/// - the length of `range` disagrees with `len`
/// - the end of `range` overflows
/// - no memory region holds a byte of `range`, and `range` is not one
///   register word
fn check_write_target(
    memory: &GuestMemory,
    range: &ByteRange,
    len: usize,
    idx: usize,
) -> Result<(), CommitError> {
    if len as u64 != range.length() {
        return Err(CommitError::PayloadLengthMismatch { effect_index: idx });
    }
    let start = range.start().raw();
    let length = range.length();
    start
        .checked_add(length)
        .ok_or(CommitError::OutOfRange { effect_index: idx })?;
    // A register word holds no bytes; its device judges the store at the
    // drain.
    if !memory.holds(start, length) && !memory.is_register(start, length) {
        return Err(CommitError::OutOfRange { effect_index: idx });
    }
    Ok(())
}

/// The number of pops this batch takes from `mailbox` before the
/// current effect.
fn pop_slot(pops: &mut Vec<(MailboxId, usize)>, mailbox: MailboxId) -> &mut usize {
    let at = match pops.iter().position(|(id, _)| *id == mailbox) {
        Some(at) => at,
        None => {
            pops.push((mailbox, 0));
            pops.len() - 1
        }
    };
    &mut pops[at].1
}

/// Refuse a `DmaEnqueue` whose issuer is missing or whose inline
/// `payload` cannot land. A payload refusal marks the issuer faulted.
///
/// The issuer ends on the refused step, so it cannot go on to poll a tag
/// group that no completion will ever wake.
fn validate_dma_enqueue(
    units: &mut UnitRegistry,
    request: &DmaRequest,
    payload: Option<&[u8]>,
    idx: usize,
) -> Result<(), CommitError> {
    // A get writes its issuer's local store and a put from local store
    // reads it, both at completion, so the issuer must exist.
    if request.local_store_range().is_some() {
        require_unit(units, request.issuer(), idx)?;
    }
    if request.direction() == DmaDirection::Get && payload.is_some() {
        units.set_status_override(request.issuer(), UnitStatus::Faulted);
        return Err(CommitError::DmaGetWithPayload { effect_index: idx });
    }
    if payload.is_some_and(|bytes| bytes.len() as u64 != request.destination().length()) {
        units.set_status_override(request.issuer(), UnitStatus::Faulted);
        return Err(CommitError::DmaPayloadLengthMismatch { effect_index: idx });
    }
    // The pipeline checks no main-storage address. The queue raises one
    // that does not translate when it reaches the transfer.
    // [CBEA p:118 s:9.1.6] the address's validity is checked asynchronous to the instruction stream, during the transfer.
    Ok(())
}

/// The guest address a label write (`RsxLabelWrite` or
/// `RsxReportTimerWrite`) at `offset` lands on under
/// `label_base`, or `None` when its four bytes leave the label area.
///
/// Both landing paths resolve the address here: the batch path and the
/// FIFO advance pass. With a zero base, `offset` is absolute and no
/// area applies.
pub(crate) fn rsx_label_address(label_base: u32, offset: u32) -> Option<u64> {
    // The semaphore, notify and report blocks all resolve against one
    // base. The method handlers keep each write in its own block.
    let in_area =
        label_base == 0 || u64::from(offset) + 4 <= cellgov_ps3_abi::lv2::rsx::reports::SIZE as u64;
    // Two u32s widened to u64: the sum cannot wrap.
    in_area.then(|| u64::from(label_base) + u64::from(offset))
}

/// What the shared-view fanout replicates of one committed effect.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FanoutSource {
    /// The fanout replicates `range`. The reservation of the unit in the
    /// second field survives the write.
    Range(ByteRange, Option<UnitId>),
    /// The fanout does not replicate this kind of effect.
    NotReplicated,
    /// A label write at `offset` that resolves to no range under the
    /// label base. Validation refuses such a write, so a committed one
    /// is an invariant break.
    UnresolvedLabel { offset: u32 },
}

impl FanoutSource {
    fn is_range(self) -> bool {
        matches!(self, Self::Range(..))
    }
}

/// What the shared-view fanout replicates of a committed `effect` under
/// `label_base`.
///
/// The fanout replicates these writes into the sibling views:
///
/// - a `SharedWriteIntent`, which spares its emitter;
/// - an `RsxLabelWrite` or `RsxReportTimerWrite`, which spares no unit,
///   because the RSX has no `UnitId`.
///
/// A conditional store commits to the source space only.
pub(crate) fn fanout_source(effect: &Effect, label_base: u32) -> FanoutSource {
    match effect {
        Effect::SharedWriteIntent { range, source, .. } => {
            FanoutSource::Range(*range, Some(*source))
        }
        Effect::RsxLabelWrite { offset, .. } | Effect::RsxReportTimerWrite { offset, .. } => {
            rsx_label_address(label_base, *offset)
                .and_then(|start| ByteRange::new(GuestAddr::new(start), 4))
                .map_or(FanoutSource::UnresolvedLabel { offset: *offset }, |range| {
                    FanoutSource::Range(range, None)
                })
        }
        _ => FanoutSource::NotReplicated,
    }
}

/// The 4-byte range a label write (`RsxLabelWrite` or
/// `RsxReportTimerWrite`) at `offset` lands on, or the
/// refusal when it falls outside the label area or guest memory.
///
/// The write counts in `rsx_label_writes_committed` before the range
/// checks, so a batch that a later effect refuses still counts it.
fn validate_rsx_label_write(
    ctx: &mut CommitContext<'_>,
    offset: u32,
    idx: usize,
) -> Result<ByteRange, CommitError> {
    *ctx.rsx_label_writes_committed = ctx.rsx_label_writes_committed.wrapping_add(1);
    let start = rsx_label_address(ctx.rsx_label_base, offset)
        .ok_or(CommitError::OutOfRange { effect_index: idx })?;
    start
        .checked_add(4)
        .ok_or(CommitError::OutOfRange { effect_index: idx })?;
    if ctx.memory.containing_region(start, 4).is_none() {
        return Err(CommitError::OutOfRange { effect_index: idx });
    }
    ByteRange::new(GuestAddr::new(start), 4).ok_or(CommitError::OutOfRange { effect_index: idx })
}

#[cfg(test)]
#[path = "tests/commit_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/dma_argument_tests.rs"]
mod dma_argument_tests;

#[cfg(test)]
#[path = "tests/commit_span_tests.rs"]
mod commit_span_tests;

#[cfg(test)]
#[path = "tests/put_bus_request_tests.rs"]
mod put_bus_request_tests;
