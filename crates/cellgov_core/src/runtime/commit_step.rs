//! [`Runtime::commit_step`] -- drives the commit pipeline for a
//! previously-returned step result, then runs the FIFO advance pass
//! and emits the commit trace record.

use cellgov_effects::Effect;
use cellgov_event::UnitId;
use cellgov_exec::{ExecutionStepResult, StallWake, UnitStatus, YieldReason};
use cellgov_mem::{ByteRange, MemError};
use cellgov_trace::HostWriter;

use crate::commit::{
    BlockReason, CommitContext, CommitError, CommitOutcome, CommitPipeline, Validated,
};
use crate::runtime::spaces::AddressSpaceId;
use crate::runtime::state::Runtime;
use crate::runtime::types::RuntimeStep;
use crate::runtime::unit_clocks::FiredEvents;
use std::collections::BTreeMap;

/// A driver-queue flag write, with its head slot's flag word as it
/// stood before the write's batch landed. `before` is `None` when the
/// slot has no flag word.
struct DriverQueueWrite {
    slot: u8,
    bits: u32,
    addr: u32,
    before: Option<u32>,
}

impl Runtime {
    /// Drive the commit pipeline for the step [`Runtime::step`] last
    /// returned, and recycle its buffers for the next step.
    ///
    /// The commit takes the unit and space from [`RuntimeStep::token`].
    /// It leaves `step.effects` and `step.runnable` empty, and keeps the
    /// step's other fields for callers that classify the completed step.
    /// A step dropped without a commit is legal. Any later call to
    /// [`Runtime::step`], a refused one included, and a restore close it.
    ///
    /// Epoch advances on every commit boundary including validation
    /// failures, so a pipeline `Err` still mutates `self.epoch`. A step
    /// whose batch the pipeline refuses dispatches no system call, fires
    /// no due event, lands no transfer and advances no RSX work. Fault
    /// and atomic-batch semantics: see
    /// [`crate::commit::CommitPipeline::process`].
    ///
    /// # Errors
    ///
    /// [`CommitError::StaleStep`] when `step` is not the step
    /// [`Runtime::step`] last returned, or that step is closed. Nothing is
    /// committed, the epoch does not advance, and `step` is unchanged.
    /// Any other error is the pipeline's.
    pub fn commit_step(&mut self, step: &mut RuntimeStep) -> Result<CommitOutcome, CommitError> {
        if self.pending_commit != Some(step.token) {
            return Err(CommitError::StaleStep);
        }
        self.pending_commit = None;
        let effects = std::mem::take(&mut step.effects);
        let outcome = self.commit_batch(
            step.token.unit(),
            step.token.space(),
            &step.result,
            &effects,
        );
        self.effects_buf = effects;
        self.effects_buf.clear();
        self.runnable_buf = std::mem::take(&mut step.runnable);
        outcome
    }

    /// Drive the commit pipeline for `result` and `effects` with no
    /// step token: the unit is the one the last step ran.
    ///
    /// It also closes the step [`Runtime::step`] last returned, so that
    /// step's [`Runtime::commit_step`] refuses after it. The epoch and
    /// fault semantics are [`Runtime::commit_step`]'s. Only the
    /// `test-support` feature builds it.
    ///
    /// # Errors
    ///
    /// [`CommitError::NoStep`] when no step has run, or a restore went
    /// back to before the first one. Nothing is committed. Any other
    /// error is the pipeline's.
    #[cfg(any(test, feature = "test-support"))]
    pub fn commit_unchecked(
        &mut self,
        result: &ExecutionStepResult,
        effects: &[Effect],
    ) -> Result<CommitOutcome, CommitError> {
        let unit = self.last_scheduled_unit.ok_or(CommitError::NoStep)?;
        self.pending_commit = None;
        let space = self.spaces.space_of(unit);
        self.commit_batch(unit, space, result, effects)
    }

    /// The commit both entry points share: `source` ran the step and its
    /// batch commits into `source_space`, the space it executed in. A DMA
    /// transfer's ends are the exception: the queue resolves them in
    /// space 0 when it reaches the transfer.
    fn commit_batch(
        &mut self,
        source: UnitId,
        source_space: AddressSpaceId,
        result: &ExecutionStepResult,
        effects: &[Effect],
    ) -> Result<CommitOutcome, CommitError> {
        self.step_woke_others = false;
        // Both commit paths end a taken external interrupt, so the clear
        // comes before the fast path.
        if result.yield_reason == YieldReason::InterruptBoundary {
            self.end_external_interrupt(result, source);
        }
        if self.trivial_commit_eligible(source, result, effects) {
            self.epoch.advance();
            // This path fires no completion, so the list this commit
            // publishes is empty.
            self.observations.dma_completions.clear();
            debug_assert!(
                !self.step_woke_others,
                "fast path reached with step_woke_others=true; \
                 allows_trivial_fast_path() must exclude every yield reason \
                 that can set the flag (Syscall, sync wakes)",
            );
            let holds_cs = self.lv2_host.unit_holds_lwmutex(source);
            self.scheduler
                .notify_yielded(source, result.yield_reason, false, holds_cs);
            return Ok(CommitOutcome::default());
        }

        let (combined_storage, deferred_rsx_effect_count) =
            self.take_deferred_rsx_effects(source_space, result, effects);
        let effects: &[Effect] = combined_storage.as_deref().unwrap_or(effects);

        // Snapshot so the post-apply DONE transition fires only for flips
        // pending at entry; a flip queued in this batch must be observable
        // as WAITING for at least one PPU step before completing.
        let flip_pending_at_entry = self.rsx_flip.pending();
        let flip_status_at_entry = self.rsx_flip.status();

        // `rsx_label_writes_committed` is threaded through CommitContext
        // so `validate()` increments it adjacent to the guard it witnesses.
        let rsx_label_base = self.resolved_rsx_label_base();
        let code_writes = self.code_writes_before(source_space, effects);
        let code_events = self.code_coherence.take(source);
        let code_event_old_words = self.code_event_old_words(source_space, &code_events);
        // A batch has siblings to check only while a shared segment is
        // mapped, so only then does the validation record the staged ranges.
        let has_siblings = !self.spaces.shared.is_empty();
        let validated = CommitPipeline::validate(
            result,
            effects,
            &mut self.commit_context(source_space, rsx_label_base),
            has_siblings,
        );
        // The views stay coherent at a stop only when no part of the batch
        // lands. So the siblings of the staged writes are checked after
        // the batch's own checks and before its first write lands.
        let mut fanout_refused = false;
        // The driver-info block lives in space 0. The words are read
        // before the batch lands, because the queued effects come first
        // in the batch.
        let (queued_driver_queue, own_driver_queue) = if source_space == AddressSpaceId::BOOT {
            let (queued, own) = effects.split_at(deferred_rsx_effect_count);
            (
                self.driver_queue_writes(queued),
                self.driver_queue_writes(own),
            )
        } else {
            (Vec::new(), Vec::new())
        };
        let mut outcome = match validated {
            Validated::Done(outcome) => outcome,
            Validated::Staged(batch) => {
                fanout_refused = batch.ranges().is_some_and(|staged| {
                    self.latch_unsettled_batch_fanout(source_space, effects, staged)
                });
                if fanout_refused {
                    Ok(CommitOutcome::default())
                } else {
                    CommitPipeline::land(
                        batch,
                        effects,
                        &mut self.commit_context(source_space, rsx_label_base),
                    )
                }
            }
        };
        if (fanout_refused || outcome.is_err()) && deferred_rsx_effect_count != 0 {
            self.pending_rsx_effects
                .extend(effects[..deferred_rsx_effect_count].iter().cloned());
        }

        // A fault-closed batch returns Ok with `fault_discarded` set
        // and applies nothing (YieldReason::Fault discards the whole
        // batch, see the crate::commit module contract), so neither
        // the shm-write witness nor the shared-view fanout may treat
        // its effects as committed -- the fanout's sibling-view
        // reservation clears are guest-visible state.
        let batch_applied = !fanout_refused && matches!(&outcome, Ok(o) if !o.fault_discarded);
        if batch_applied {
            let writer = self.lv2_host.process_of_unit(source);
            self.lv2_host.note_committed_effects(writer, effects);
            self.invalidate_committed_code(effects, rsx_label_base);
            self.record_code_writes(source, source_space, &code_writes);
            self.apply_code_events(source, source_space, &code_events, &code_event_old_words);
            // Same batch boundary: writes landing in a shared view
            // replicate to sibling views before any checkpoint hashes.
            let fanout_cleared = self.fanout_shared_writes(source_space, effects);
            if let Ok(ref mut o) = outcome {
                o.reservations_cleared += fanout_cleared;
            }
        }

        // The RSX control registers live in space 0; a child-space
        // write at the same numeric address is different memory
        // (equal numeric addresses in different spaces never alias,
        // see the spaces module doc) and must not move the cursor.
        if self.rsx_mirror_writes
            && batch_applied
            && source_space == crate::runtime::spaces::AddressSpaceId::BOOT
        {
            self.mirror_rsx_control_register_writes(effects);
        }
        // A queued driver-queue write comes before the step's own stores,
        // so a byte that one of them covers keeps the stored value.
        if batch_applied {
            let own = &effects[deferred_rsx_effect_count..];
            self.land_driver_queue_writes(&queued_driver_queue, own);
            self.land_driver_queue_writes(&own_driver_queue, &[]);
        }
        // A Raw SPU's window lives in its creator's space, so the batch
        // reaches it only from there.
        if batch_applied {
            self.route_raw_spu_window_accesses(source_space, effects);
        }

        // Every caller stops the run at a batch that the pipeline refused,
        // so after one the commit fires no event and lands nothing.
        let refused = outcome.is_err();
        let mut fired = FiredEvents::default();
        if result.yield_reason == YieldReason::Syscall && !refused {
            fired = self.fire_events_before_dispatch();
            // An event before the call can latch a run-stopping refusal.
            // Every caller stops the run at it, so the commit does not
            // dispatch the call.
            if self.landed_refusal().is_none() {
                self.dispatch_syscall(result, source);
            }
        }
        // The drained batch and the call can each change a device's line,
        // an outlet's binding or its pending byte.
        if batch_applied && self.landed_refusal().is_none() {
            self.sample_device_lines(source);
        }
        // Park before firing completions: fire_dma_completions sets the
        // wake override (Runnable) for every issuer whose completion
        // just landed and that is neither Finished nor Faulted, which
        // overwrites this Blocked override. The wake does not depend on
        // the tag: the unit reads its tag groups from the queue at its
        // next step.
        // Reverse order would leave the SPU Blocked even when its wake
        // just fired.
        //
        // Only a batch that applied leaves a completion to wake the
        // park. One batch can hold both a DmaEnqueue and the tag-status
        // read that waits on it. A refusal discards the transfer the
        // unit parks on, so no completion fires to wake the park.
        // A refused enqueue marks its issuer Faulted, which covers that
        // shape. This guard covers the other one: the enqueue passed its
        // checks, and a later effect's refusal discarded it.
        if result.yield_reason == YieldReason::DmaWait && batch_applied {
            self.registry
                .set_status_override(source, UnitStatus::Blocked);
            if let Ok(ref mut o) = outcome {
                o.blocked_units.push((source, BlockReason::DmaWait));
            }
        }
        // A channel stall parks the same way.
        if result.yield_reason == YieldReason::ChannelStall && batch_applied {
            self.park_channel_stall(source, &mut outcome);
        }
        self.epoch.advance();
        // A unit that this commit's dispatch woke, or whose reservation
        // this commit's writes cleared, resumes at this commit's tick. A
        // unit that a due event wakes resumes at the event's tick.
        self.wake_reservation_lost_waiters();
        self.registry.sync_clocks(self.time);
        let (mut due, mut timer_due) = fired;
        if !refused {
            let (dispatch_due, dispatch_timer_due) = self.fire_due_events(self.time);
            due.extend(dispatch_due);
            timer_due.extend(dispatch_timer_due);
            self.serve_spu_thread_interrupt_mailbox(source);
        }

        // A unit that stopped itself reports the stop it can resume from.
        let stopped = if result.yield_reason == YieldReason::Finished {
            let stopped = self
                .registry
                .get(source)
                .and_then(|unit| unit.stop_registers());
            // A thread exit lands the transfers the thread still had
            // queued.
            if !refused {
                due.extend(self.settle_finished_unit(source, stopped));
            }
            stopped
        } else {
            None
        };
        // When this commit left the issuer parked or finished, the lowest
        // runnable clock can sit past this commit's tick. An event due
        // before that clock fires here, in this commit. A PPU thread this
        // commit parked, woke or saw yield changes which ones hold the
        // PPE, and so which clock is lowest.
        self.place_ppe_threads();
        self.registry.sync_clocks(self.time);
        let lowest = match self.next_event_time() {
            Some(_) if !refused => self.registry.lowest_runnable_clock(),
            _ => None,
        };
        if let Some(lowest) = lowest {
            let (later_due, later_timer_due) = self.fire_due_events(lowest);
            due.extend(later_due);
            timer_due.extend(later_timer_due);
        }
        if let Ok(ref mut o) = outcome {
            o.dma_completions_fired = due.len();
        }
        self.observations.dma_completions.clear();
        self.observations
            .dma_completions
            .extend(due.iter().map(|(c, payload)| (*c, payload.is_some())));
        let stop_latched = refused || self.landed_refusal().is_some();
        self.project_raw_spu_windows(source, stopped.is_some(), !due.is_empty(), stop_latched);

        // A batch that the pipeline refused, or a refusal that this commit
        // latched, is the run's last guest-visible event. The RSX does not
        // consume the FIFO or complete a flip after either.
        if !refused && self.landed_refusal().is_none() {
            self.run_rsx_advance_pass();
            if flip_pending_at_entry && self.rsx_flip.complete_pending_flip() {
                self.publish_flip_done_to_driver_info();
            }
        }
        if self.rsx_mirror_writes {
            self.mirror_flip_status(flip_status_at_entry);
        }

        // Every guest write of this commit has landed, and any of them
        // can have cleared the reservation of a unit waiting on an event.
        self.wake_reservation_lost_waiters();
        // The runnable set a caller reads before the next step is the
        // one that step chooses from.
        self.place_ppe_threads();
        self.registry.sync_clocks(self.time);

        // Breaks logged after the dispatch-time drain (apply_lv2_effects
        // inside the dispatch folds, the RSX mirror failures above) must
        // trace inside this commit's window: fire_timer_wakes drains only
        // when its queue is non-empty, and on a process-exit final commit
        // there is no later boundary to pick them up.
        self.drain_invariant_breaks_to_trace();
        // Host-side reads of a reserved region during this commit (an
        // LV2 arm or the RSX model reading guest memory) attribute to
        // the committing unit.
        self.drain_provisional_reads_to_trace(source);
        self.emit_commit_trace(source, &outcome, &due, &timer_due, stopped);

        let holds_cs = self.lv2_host.unit_holds_lwmutex(source);
        self.scheduler
            .notify_yielded(source, result.yield_reason, self.step_woke_others, holds_cs);

        outcome
    }

    /// Fires each event due by this commit's tick before the commit
    /// dispatches its system call, and returns the fired events.
    ///
    /// An event due before the commit's tick takes effect at its own tick,
    /// so the dispatch sees its result. For example, a paused thread whose
    /// decrementer deadline came first is running when the dispatch raises
    /// its plug. The commit's writes already landed, so a waiter whose
    /// reservation they cleared resumes at this commit's tick.
    fn fire_events_before_dispatch(&mut self) -> FiredEvents {
        self.wake_reservation_lost_waiters();
        self.registry.sync_clocks(self.time);
        self.fire_due_events(self.time)
    }

    /// The commit pipeline's view of the runtime for a batch that commits
    /// into `space`.
    fn commit_context(&mut self, space: AddressSpaceId, rsx_label_base: u32) -> CommitContext<'_> {
        let (memory, reservations) = crate::runtime::spaces::resolve_commit_targets(
            &mut self.memory,
            &mut self.reservations,
            &mut self.spaces,
            space,
        );
        CommitContext {
            space: space.raw(),
            memory,
            units: &mut self.registry,
            mailboxes: &mut self.mailbox_registry,
            signals: &mut self.signal_registry,
            dma_queue: &mut self.dma_queue,
            dma_latency: self.dma_latency.as_ref(),
            now: self.time,
            reservations,
            rsx_label_base,
            rsx_flip: &mut self.rsx_flip,
            rsx_label_writes_committed: &mut self.rsx_label_writes_committed,
            tap: self.tap.as_deref_mut(),
        }
    }

    /// Trivial-step fast path under FaultDriven: the step left nothing
    /// for the slow path to commit, fire or advance. Trace is off in
    /// this mode.
    ///
    /// The host can forbid the fast path with
    /// [`Runtime::set_trivial_commit_fast_path`].
    ///
    /// The RSX half of the predicate must be the exact negation of the
    /// slow-path advance trigger (`get != put || !call_stack.is_empty()`),
    /// or a mid-CALL state with `get == put` would skip the drain.
    #[inline]
    fn trivial_commit_eligible(
        &self,
        source: UnitId,
        result: &ExecutionStepResult,
        effects: &[Effect],
    ) -> bool {
        self.trivial_commit_fast_path
            && self.mode == crate::runtime::types::RuntimeMode::FaultDriven
            && effects.is_empty()
            && result.fault.is_none()
            && result.yield_reason.allows_trivial_fast_path()
            && self.dma_queue.is_empty()
            && self.timer_wakes.is_empty()
            && self.pending_rsx_effects.is_empty()
            && self.rsx_cursor.get() == self.rsx_cursor.put()
            && self.rsx_call_stack.is_empty()
            && !self.rsx_flip.pending()
            // A Raw SPU's step changes the state its window projects.
            && !self.lv2_host.raw_spu_units().any(|(_, raw)| raw == source)
            // A mailbox write emits no effect. LV2 serves the word an SPU
            // thread's step left in its interrupt mailbox only on the slow
            // path.
            && self
                .registry
                .get(source)
                .and_then(|unit| unit.out_mailboxes())
                .is_none_or(|mailboxes| mailboxes.out_intr_mbox.is_none())
    }

    /// Prepend the RSX effects that the previous commit's advance pass
    /// deferred to this batch. Returns the combined batch, or `None`
    /// when the batch carries no deferred effects, and the count of
    /// deferred effects at its front.
    ///
    /// The advance pass reads space 0 (`Runtime::memory`), so its
    /// deferred effects target space-0 addresses and may only join
    /// a space-0 batch; a child-space batch leaves them queued for
    /// the next space-0 commit. Allocates only when prepending.
    ///
    /// A faulting batch is no carrier either. Hard rule 4 discards
    /// the faulting unit's own effects, and the advance pass's are
    /// not that unit's: which batch carries them is a scheduling
    /// accident, so riding on one that faults would lose guest work
    /// the pipeline had already accepted. They stay queued.
    fn take_deferred_rsx_effects(
        &mut self,
        source_space: AddressSpaceId,
        result: &ExecutionStepResult,
        effects: &[Effect],
    ) -> (Option<Vec<Effect>>, usize) {
        if self.pending_rsx_effects.is_empty()
            || source_space != AddressSpaceId::BOOT
            || result.yield_reason == YieldReason::Fault
        {
            return (None, 0);
        }
        let count = self.pending_rsx_effects.len();
        let combined = self
            .pending_rsx_effects
            .drain(..)
            .chain(effects.iter().cloned())
            .collect();
        (Some(combined), count)
    }

    /// Drops every unit's predecoded code over the bytes a committed batch wrote.
    ///
    /// The fanout's sibling-view copies go through `host_write`, which
    /// drops the code at each alias.
    fn invalidate_committed_code(&mut self, effects: &[Effect], rsx_label_base: u32) {
        let written = effects.iter().filter_map(|effect| match effect {
            Effect::RsxLabelWrite { offset, .. } => ByteRange::new(
                cellgov_mem::GuestAddr::new(u64::from(rsx_label_base) + u64::from(*offset)),
                4,
            ),
            _ => committed_store_range(effect),
        });
        let merged = merge_ranges(written.collect());
        if merged.is_empty() {
            return;
        }
        // One walk of the registry per batch: most units cache no code.
        for unit in self.registry.code_caches_mut() {
            for range in &merged {
                unit.invalidate_code(range.start().raw(), range.length());
            }
        }
    }

    /// Return the block reason a channel-stalled unit parks under. The unit names
    /// the event that ends the park, and the trace keeps the block
    /// reasons the mailbox and tag-status parks have always had.
    fn stall_block_reason(&mut self, source: UnitId) -> BlockReason {
        let Some(stall) = self
            .registry
            .get(source)
            .and_then(|unit| unit.channel_stall())
        else {
            self.lv2_host.log_invariant_break(
                "runtime.channel_stall_unnamed",
                format_args!(
                    "{source:?} yielded ChannelStall without naming the channel; \
                     it parks until any waker reaches it"
                ),
            );
            return BlockReason::MailboxEmpty;
        };
        match stall.wake {
            StallWake::MailboxDelivery => BlockReason::MailboxEmpty,
            StallWake::DmaCompletion | StallWake::CommandQueueSlot | StallWake::MultisourceSync => {
                BlockReason::DmaWait
            }
            StallWake::OutboundMailboxRead => BlockReason::OutboundMailboxFull,
            StallWake::SignalWrite(_) => BlockReason::SignalEmpty,
            StallWake::AtomicCommandCompletion => BlockReason::AtomicStatusEmpty,
            StallWake::Event => BlockReason::EventWait,
        }
    }

    /// Park a channel-stalled unit and record its block reason. An
    /// event the unit's own clock raises has no producer to end the
    /// park, so a deadline does.
    fn park_channel_stall(
        &mut self,
        source: UnitId,
        outcome: &mut Result<CommitOutcome, CommitError>,
    ) {
        let reason = self.stall_block_reason(source);
        self.registry
            .set_status_override(source, UnitStatus::Blocked);
        if let Ok(o) = outcome {
            o.blocked_units.push((source, reason));
        }
        let Some(deadline) = self
            .registry
            .get(source)
            .and_then(|unit| unit.event_deadline())
        else {
            return;
        };
        self.arm_timer_wake(
            deadline,
            source,
            crate::TimerWakeKind::UnitEvent,
            "runtime.commit_step_unit_event_timer_wake_displaced",
            "parked on its own clock's event",
        );
    }

    /// Advance the RSX FIFO after unit effects commit and DMA completions
    /// fire, and before state-hash checkpoints emit. Emitted effects land
    /// in `pending_rsx_effects` and commit with the next batch
    /// (atomic-batch contract), except driver-queue flag bits that no
    /// queued effect precedes, which land in this pass; cursor
    /// mutations land in THIS batch's
    /// state-hash checkpoint.
    ///
    /// Before the walker runs, the bring-up GET catch-up reconciles
    /// `cursor.get` with the title's MMIO GET, so the walker starts from
    /// the read position libgcm staged at FIFO bring-up. Ownership
    /// rationale on [`Self::mirror_rsx_control_register_writes`].
    fn run_rsx_advance_pass(&mut self) {
        if self.rsx_consume_fifo {
            self.catch_up_cursor_get_from_mmio();
        }
        if self.rsx_cursor.get() == self.rsx_cursor.put() && self.rsx_call_stack.is_empty() {
            return;
        }
        // Re-resolved rather than reusing the value the commit
        // pipeline ran under: a `sys_rsx_context_allocate` in this
        // same batch dispatched above, and the drain that follows
        // it is already in the base-relative regime.
        let advance_label_base = self.resolved_rsx_label_base();
        let rsx_ctx = self.lv2_host.sys_rsx_context();
        let iomap = crate::rsx::IoMap {
            ea: rsx_ctx.iomap_ea,
            io: rsx_ctx.iomap_io,
            size: rsx_ctx.iomap_size,
        };
        // The pass queues into a vector of its own, so every effect in
        // it is one this pass queued.
        let mut queued = Vec::new();
        let advance_outcome = crate::rsx::advance::rsx_advance(
            &self.memory,
            &iomap,
            &mut self.rsx_cursor,
            &mut self.rsx_sem_offset,
            advance_label_base,
            &mut self.rsx_call_stack,
            &self.rsx_methods,
            &mut queued,
            self.time,
        );
        self.rsx_set_reference_dispatches = self
            .rsx_set_reference_dispatches
            .wrapping_add(u64::from(advance_outcome.set_references_dispatched));
        self.land_queued_rsx_driver_queue_flags(queued);

        // Gated on rsx_consume_fifo so reserved-region titles keep
        // their MMIO slots untouched when the consumer is off.
        if self.rsx_consume_fifo && advance_outcome.reached_put() {
            self.mirror_rsx_cursor_to_mmio();
            self.assert_ref_addr_mirrors_cursor();
        }
    }

    /// Project a changed flip status into its guest-memory mirror.
    /// `rsx_flip` is the authoritative model; the mirror at
    /// `RSX_FLIP_STATUS_MIRROR_ADDR` is a best-effort projection for
    /// titles that poll the address. A failed write drops the
    /// projection (typed invariant break), and the model advance stands.
    fn mirror_flip_status(&mut self, status_at_entry: u8) {
        let flip_status_now = self.rsx_flip.status();
        if flip_status_now == status_at_entry {
            return;
        }
        let addr = crate::rsx::RSX_FLIP_STATUS_MIRROR_ADDR;
        if let Err(err) = self.write_rsx_mirror_u32(addr, flip_status_now as u32) {
            self.lv2_host.log_invariant_break(
                "dispatch.rsx_flip_status_mirror_failed",
                format_args!(
                    "RSX flip-status mirror write failed at \
                     addr=0x{addr:016x} length=4: {err}; \
                     rsx_flip model advance retained, guest-visible \
                     mirror byte stale",
                ),
            );
        }
    }

    /// Set the completed-flip bit in the flip head's word of the
    /// driver-info block, where libgcm_sys.sprx's flip-status getter
    /// reads it. Before `sys_rsx_context_allocate` publishes a block,
    /// there is nothing to set.
    fn publish_flip_done_to_driver_info(&mut self) {
        use cellgov_ps3_abi::lv2::rsx::driver_info;
        let ctx = self.lv2_host.sys_rsx_context();
        if !ctx.allocated {
            return;
        }
        let addr = ctx.driver_info_addr
            + (driver_info::HEAD_FLIP_FLAGS_OFFSET
                + driver_info::FLIP_HEAD * driver_info::HEAD_STRIDE) as u32;
        let Some(word) = self.read_boot_u32(addr) else {
            self.lv2_host.log_invariant_break(
                "dispatch.rsx_flip_done_driver_info_unmapped",
                format_args!(
                    "flip completed but the driver-info head word at 0x{addr:08x} is \
                     unmapped; the flip status libgcm reads stays WAITING",
                ),
            );
            return;
        };
        if let Err(err) = self.write_rsx_mirror_u32(addr, word | driver_info::FLIP_DONE) {
            self.lv2_host.log_invariant_break(
                "dispatch.rsx_flip_done_driver_info_write_failed",
                format_args!(
                    "flip completed but the driver-info head word write at 0x{addr:08x} \
                     failed: {err}; the flip status libgcm reads stays WAITING",
                ),
            );
        }
    }

    /// Land the driver-queue flag bits in `queued`, the effects this
    /// advance pass queued, and append the other effects to the pending
    /// queue in their order.
    ///
    /// Bits that no queued effect precedes land in this pass, before the
    /// cursor mirror. The word holds them when the set reference behind
    /// the method lands, as the reference console's
    /// `rsx_driver_queue_flags` capture reads them. Bits behind a label
    /// write or a flip request wait in the queue, so they never overtake
    /// FIFO work that the RSX ran before them.
    fn land_queued_rsx_driver_queue_flags(&mut self, queued: Vec<Effect>) {
        let mut held = !self.pending_rsx_effects.is_empty();
        let mut now = Vec::new();
        for effect in queued {
            if !held && matches!(effect, Effect::RsxDriverQueueFlags { .. }) {
                now.push(effect);
            } else {
                held = true;
                self.pending_rsx_effects.push(effect);
            }
        }
        let writes = self.driver_queue_writes(&now);
        self.land_driver_queue_writes(&writes, &[]);
    }

    /// The driver-queue flag writes in `effects`, each with its flag
    /// word as it stands now.
    fn driver_queue_writes(&self, effects: &[Effect]) -> Vec<DriverQueueWrite> {
        use cellgov_ps3_abi::lv2::rsx::driver_info;
        let ctx = self.lv2_host.sys_rsx_context();
        effects
            .iter()
            .filter_map(|effect| match *effect {
                Effect::RsxDriverQueueFlags { slot, bits } => Some((slot, bits)),
                _ => None,
            })
            .map(|(slot, bits)| {
                let addr = ctx.driver_info_addr
                    + (driver_info::HEAD_FLIP_FLAGS_OFFSET
                        + usize::from(slot) * driver_info::HEAD_STRIDE)
                        as u32;
                // A slot at or past the slot count has no flag word in the
                // block.
                let has_word = ctx.allocated && usize::from(slot) < driver_info::DRIVER_QUEUE_SLOTS;
                DriverQueueWrite {
                    slot,
                    bits,
                    addr,
                    before: has_word.then(|| self.read_boot_u32(addr)).flatten(),
                }
            })
            .collect()
    }

    /// OR each write's bits into its head slot's flag word. A byte that
    /// a store in `later` covers keeps the value that store left: the
    /// RSX's write came first. Before `sys_rsx_context_allocate`
    /// publishes a block, or for a slot past the slot count, there is no
    /// word to set. The pass then drops the bits and logs an invariant
    /// break.
    fn land_driver_queue_writes(&mut self, writes: &[DriverQueueWrite], later: &[Effect]) {
        let mut set: BTreeMap<u32, u32> = BTreeMap::new();
        for w in writes {
            let (slot, bits, addr) = (w.slot, w.bits, w.addr);
            let Some(before) = w.before else {
                self.lv2_host.log_invariant_break(
                    "dispatch.rsx_driver_queue_flags_unmapped",
                    format_args!(
                        "driver-queue method of head slot {slot} committed but its flag word \
                         at 0x{addr:08x} is not allocated, past the slot count or not mapped; \
                         bits {bits:#010x} dropped",
                    ),
                );
                continue;
            };
            let word = set.get(&addr).copied().unwrap_or(before) | bits;
            set.insert(addr, word);
            let word = self.keep_later_stored_bytes(addr, word, later);
            if let Err(err) = self.write_rsx_mirror_u32(addr, word) {
                self.lv2_host.log_invariant_break(
                    "dispatch.rsx_driver_queue_flags_write_failed",
                    format_args!(
                        "driver-queue flag word write of head slot {slot} at 0x{addr:08x} \
                         failed: {err}; bits {bits:#010x} dropped",
                    ),
                );
            }
        }
    }

    /// `word` with each byte of the flag word at `addr` that a store in
    /// `later` covers replaced by the byte memory holds now.
    #[inline]
    fn keep_later_stored_bytes(&self, addr: u32, word: u32, later: &[Effect]) -> u32 {
        let Some(now) = self.read_boot_u32(addr) else {
            return word;
        };
        let now = now.to_be_bytes();
        let mut bytes = word.to_be_bytes();
        for (i, byte) in (0u64..).zip(bytes.iter_mut()) {
            let at = u64::from(addr) + i;
            let covered = later
                .iter()
                .filter_map(committed_store_range)
                .any(|r| r.start().raw() <= at && at - r.start().raw() < r.length());
            if covered {
                *byte = now[i as usize];
            }
        }
        u32::from_be_bytes(bytes)
    }

    /// Base every `RsxLabelWrite` offset resolves against.
    ///
    /// `sys_rsx_context_allocate` publishes the `RsxReports` base into
    /// the same LV2 context this pass already reads the iomap window
    /// from, and that base -- not the seeded field -- is what a title's
    /// label offsets are relative to once GCM has run. libgcm_sys.sprx
    /// works the same way. Its label and report address getters read
    /// the block offsets out of the driver-info block the kernel
    /// published at context allocate, then add them to that same base.
    ///
    /// Before 670 runs `reports_addr` is zero and
    /// [`Runtime::set_rsx_label_base`]'s seed stands in, which is also
    /// zero unless a scenario set one -- the absolute-offset regime the
    /// commit pipeline documents.
    fn resolved_rsx_label_base(&self) -> u32 {
        match self.lv2_host.sys_rsx_context().reports_addr {
            0 => self.rsx_label_base,
            published => published,
        }
    }

    /// Monotonic one-shot GET catch-up: advance `cursor.get` to
    /// `mem[GET_ADDR]` iff the MMIO value is strictly greater.
    /// Ownership rationale on
    /// [`Self::mirror_rsx_control_register_writes`].
    fn catch_up_cursor_get_from_mmio(&mut self) {
        let Some(get_addr) = self
            .lv2_host
            .sys_rsx_context()
            .control_slot(crate::rsx::control_register::GET_OFFSET)
        else {
            return;
        };
        let Some(mmio_get) = self.read_boot_u32(get_addr) else {
            return;
        };
        if mmio_get > self.rsx_cursor.get() {
            self.rsx_cursor.set_get(mmio_get);
        }
    }

    /// Post-writeback invariant: `mem[REF_ADDR]` equals
    /// `cursor.current_reference()`. Debug builds panic; release
    /// builds emit a typed invariant break.
    fn assert_ref_addr_mirrors_cursor(&mut self) {
        let Some(ref_addr) = self
            .lv2_host
            .sys_rsx_context()
            .control_slot(crate::rsx::control_register::REF_OFFSET)
        else {
            return;
        };
        let expected = self.rsx_cursor.current_reference();
        let Some(observed) = self.read_boot_u32(ref_addr) else {
            self.lv2_host.log_invariant_break(
                "dispatch.rsx_ref_addr_post_writeback_unmapped",
                format_args!(
                    "post-writeback read of REF_ADDR returned None (range unmapped); \
                     expected cursor.current_reference() = 0x{expected:08x}",
                ),
            );
            return;
        };
        debug_assert!(
            observed == expected,
            "mem[REF_ADDR] = 0x{observed:08x} but cursor.current_reference() = 0x{expected:08x} \
             after mirror_rsx_cursor_to_mmio; the writeback dropped or was clobbered",
        );
        if observed != expected {
            self.lv2_host.log_invariant_break(
                "dispatch.rsx_ref_addr_post_writeback_mismatch",
                format_args!(
                    "mem[REF_ADDR] = 0x{observed:08x} after writeback but cursor.current_reference() \
                     = 0x{expected:08x}; the writeback was dropped or clobbered",
                ),
            );
        }
    }

    /// Project the cursor's `current_reference` and `get` into the
    /// MMIO control-register slots (`REF_ADDR`, `GET_ADDR`). The
    /// title's libgcm spin-poll on `dma.ref` clears when the
    /// SET_REFERENCE value it baked into the FIFO stream lands here.
    /// On a failed write the projection is dropped (typed invariant
    /// break) and the cursor model advance stands.
    fn mirror_rsx_cursor_to_mmio(&mut self) {
        use crate::rsx::control_register;
        let ctx = self.lv2_host.sys_rsx_context();
        let (Some(ref_addr), Some(get_addr)) = (
            ctx.control_slot(control_register::REF_OFFSET),
            ctx.control_slot(control_register::GET_OFFSET),
        ) else {
            return;
        };
        let writes = [
            (ref_addr, self.rsx_cursor.current_reference()),
            (get_addr, self.rsx_cursor.get()),
        ];
        for (addr, value) in writes {
            if let Err(err) = self.write_rsx_mirror_u32(addr, value) {
                self.lv2_host.log_invariant_break(
                    "dispatch.rsx_cursor_mmio_writeback_failed",
                    format_args!(
                        "RSX cursor->MMIO writeback failed at addr=0x{addr:08x} value=0x{value:08x}: {err}; \
                         cursor model advance retained, guest-visible MMIO byte stale",
                    ),
                );
            }
        }
    }

    /// Mirror committed guest writes to the context window's `put` and
    /// `ref` slots into [`Self::rsx_cursor`]; before a window opens there
    /// are no slots to mirror. Reads from committed
    /// memory rather than the effect payload so partial-overlap writes
    /// resolve to the value the pipeline applied. Only full 4-byte slot
    /// coverage mirrors; sub-word stores still apply to memory but
    /// leave the cursor alone.
    ///
    /// `get` is not mirrored here. The walker owns
    /// `get` in steady state. libgcm's published control structure
    /// carries `put`, `get` and `ref` as three separate words. In the
    /// NV4-family DMA pusher the envytools / nouveau project
    /// documents, the CPU advances `put` to publish work, and the
    /// engine advances `get` as it consumes commands. The CPU writes
    /// `get` once at FIFO bring-up to seed the initial read position.
    /// [`Self::catch_up_cursor_get_from_mmio`]
    /// picks up that seed at walker invocation, monotonically -- a
    /// per-effect mirror here would let a mid-walk guest GET write
    /// yank the cursor backward against an active walker. The reverse
    /// projection lives in [`Self::mirror_rsx_cursor_to_mmio`].
    ///
    /// Runs after the batch applies and before the FIFO advance pass, so
    /// the drain sees the new
    /// put / ref in the same batch.
    fn mirror_rsx_control_register_writes(&mut self, effects: &[Effect]) {
        use crate::rsx::control_register;
        enum Slot {
            Put,
            Ref,
        }
        let ctx = self.lv2_host.sys_rsx_context();
        let (Some(put_addr), Some(ref_addr)) = (
            ctx.control_slot(control_register::PUT_OFFSET),
            ctx.control_slot(control_register::REF_OFFSET),
        ) else {
            return;
        };
        let slots = [(put_addr, Slot::Put), (ref_addr, Slot::Ref)];
        for effect in effects {
            let Effect::SharedWriteIntent { range, .. } = effect else {
                continue;
            };
            let write_start = range.start().raw();
            let write_end = write_start.saturating_add(range.length());
            for (slot_addr, slot) in slots.iter() {
                let slot_start = *slot_addr as u64;
                let slot_end = slot_start + 4;
                let covers = write_start <= slot_start && write_end >= slot_end;
                if !covers {
                    continue;
                }
                let Some(value) = self.read_boot_u32(*slot_addr) else {
                    continue;
                };
                match slot {
                    Slot::Put => self.rsx_cursor.set_put(value),
                    Slot::Ref => self.rsx_cursor.set_reference(value),
                }
            }
        }
    }

    /// Write `value` big-endian to the boot-space word at `addr` as the
    /// RSX mirror writer.
    #[inline]
    fn write_rsx_mirror_u32(&mut self, addr: u32, value: u32) -> Result<usize, MemError> {
        self.host_write(
            HostWriter::RsxMirror,
            AddressSpaceId::BOOT,
            ByteRange::contiguous_u32(addr, 4),
            &value.to_be_bytes(),
            None,
        )
    }

    /// Read the big-endian boot-space word at `addr`, or `None` when the
    /// memory refuses the read: a byte is unmapped, strictly reserved or
    /// a device owns it.
    #[inline]
    fn read_boot_u32(&self, addr: u32) -> Option<u32> {
        let bytes = self.memory.read(ByteRange::contiguous_u32(addr, 4))?;
        <[u8; 4]>::try_from(&*bytes).ok().map(u32::from_be_bytes)
    }

    #[cfg(all(test, debug_assertions))]
    pub(crate) fn test_only_assert_ref_addr_mirrors_cursor(&mut self) {
        self.assert_ref_addr_mirrors_cursor();
    }

    #[cfg(test)]
    pub(crate) fn test_only_catch_up_cursor_get_from_mmio(&mut self) {
        self.catch_up_cursor_get_from_mmio();
    }
}

/// Sort `ranges` by start and merge each range that overlaps or touches
/// the one before it.
fn merge_ranges(mut ranges: Vec<ByteRange>) -> Vec<ByteRange> {
    ranges.sort_by_key(|range| range.start().raw());
    let mut merged: Vec<ByteRange> = Vec::with_capacity(ranges.len());
    for range in ranges {
        let Some(prior) = merged.last_mut() else {
            merged.push(range);
            continue;
        };
        if prior.end().raw() < range.start().raw() {
            merged.push(range);
            continue;
        }
        let end = prior.end().raw().max(range.end().raw());
        *prior = ByteRange::new(prior.start(), end - prior.start().raw())
            .expect("merged committed ranges remain addressable");
    }
    merged
}

/// The guest bytes a unit's store effect writes when its batch commits.
///
/// An RSX label write is `None` here: its address needs the RSX label
/// base, which the caller resolves. A driver-queue flag write is also
/// `None`: the runtime lands it through a host write after the batch.
#[inline]
pub(super) fn committed_store_range(effect: &Effect) -> Option<ByteRange> {
    match effect {
        Effect::SharedWriteIntent { range, .. } | Effect::ConditionalStore { range, .. } => {
            Some(*range)
        }
        Effect::RsxLabelWrite { .. } | Effect::RsxDriverQueueFlags { .. } => None,
        // These effects land no guest-memory bytes at commit. A DMA
        // transfer lands at completion through `host_write`; a
        // local-store write is outside guest memory.
        Effect::DmaEnqueue { .. }
        | Effect::SpuLocalStoreWrite { .. }
        | Effect::MailboxSend { .. }
        | Effect::MailboxReceiveAttempt { .. }
        | Effect::MailboxPop { .. }
        | Effect::WaitOnEvent { .. }
        | Effect::WakeUnit { .. }
        | Effect::SignalUpdate { .. }
        | Effect::SpuSignalWrite { .. }
        | Effect::FaultRaised { .. }
        | Effect::TraceMarker { .. }
        | Effect::ReservationAcquire { .. }
        | Effect::RsxFlipRequest { .. }
        | Effect::SharedReadIntent { .. }
        | Effect::ClockRead { .. }
        | Effect::SpuLocalStoreRead { .. }
        | Effect::MfcInvalidCommand { .. } => None,
    }
}

#[cfg(test)]
#[path = "tests/commit_step_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/space_batch_tests.rs"]
mod space_batch_tests;

#[cfg(test)]
#[path = "tests/dma_refusal_status_tests.rs"]
mod dma_refusal_status_tests;

#[cfg(test)]
#[path = "tests/rsx_mirror_guard_tests.rs"]
mod rsx_mirror_guard_tests;

#[cfg(test)]
#[path = "tests/stale_step_tests.rs"]
mod stale_step_tests;

#[cfg(test)]
#[path = "tests/trivial_commit_switch_tests.rs"]
mod trivial_commit_switch_tests;

#[cfg(test)]
#[path = "tests/stop_lands_nothing_after_tests.rs"]
mod stop_lands_nothing_after_tests;

#[cfg(test)]
#[path = "tests/refused_batch_syscall_tests.rs"]
mod refused_batch_syscall_tests;

#[cfg(test)]
#[path = "tests/refused_batch_rsx_tests.rs"]
mod refused_batch_rsx_tests;

#[cfg(test)]
#[path = "tests/refused_batch_due_event_tests.rs"]
mod refused_batch_due_event_tests;
