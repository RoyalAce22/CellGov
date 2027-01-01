//! [`Runtime::commit_step`] -- drives the commit pipeline for a
//! previously-returned step result, then runs the FIFO advance pass
//! and emits the commit trace record.

use cellgov_effects::Effect;
use cellgov_event::UnitId;
use cellgov_exec::{ExecutionStepResult, StallWake, UnitStatus, YieldReason};
use cellgov_mem::{ByteRange, MemError, RegisterTick};
use cellgov_trace::HostWriter;

use crate::commit::{
    BlockReason, CommitContext, CommitError, CommitOutcome, CommitPipeline, Validated,
};
use crate::runtime::spaces::AddressSpaceId;
use crate::runtime::state::Runtime;
use crate::runtime::types::RuntimeStep;
use crate::runtime::unit_clocks::FiredEvents;

impl Runtime {
    /// Commits the step returned by [`Runtime::step`] and recycles its buffers.
    ///
    /// Leaves `step.effects` and `step.runnable` empty. A new step attempt
    /// or restore closes any uncommitted step. A pipeline failure advances
    /// the epoch, discards the batch, and skips syscalls and due events.
    ///
    /// # Errors
    ///
    /// Returns [`CommitError::StaleStep`] for a closed or superseded step.
    /// That error leaves the step and epoch intact. Other errors come from
    /// the commit pipeline.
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

        // A store of the batch reaches a device at the commit's tick.
        self.memory.set_register_tick(RegisterTick(self.time.raw()));
        let lines_before = self.device_lines_now();
        let mask_stores = self.mask_stores_of(source_space, effects);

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
        // mapped, so only then does the validation record the stage of
        // each shared write.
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
        let mut outcome = match validated {
            Validated::Done(outcome) => outcome,
            Validated::Staged(batch) => {
                let aliases = self.latch_unsettled_batch_fanout(source_space, &batch);
                fanout_refused = aliases.is_none();
                match aliases {
                    None => Ok(CommitOutcome::default()),
                    Some(aliases) => CommitPipeline::land(
                        batch,
                        &aliases,
                        effects,
                        &mut self.commit_context(source_space, rsx_label_base),
                    ),
                }
            }
        };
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
            let fanout_cleared = self.fanout_shared_writes(source_space, effects, rsx_label_base);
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
        // The driver-info block lives in space 0.
        if batch_applied && source_space == AddressSpaceId::BOOT {
            self.land_driver_queue_flags(effects);
        }
        let mut fired = FiredEvents::default();
        if batch_applied {
            // A Raw SPU's window lives in its creator's space, so the batch
            // reaches it only from there.
            self.route_raw_spu_window_accesses(source_space, effects);
            // An earlier event that this commit fires must not see a line that
            // the batch raised, or a mask that it stored.
            self.note_risen_lines(&lines_before);
            self.keep_mask_stores(mask_stores);
            fired = self.route_spu_area_stores_after_due_events(source_space, effects);
        }

        // Every caller stops the run at a batch that the pipeline refused,
        // so after one the commit fires no event and lands nothing.
        let refused = outcome.is_err();
        // [PPC-Book3 p:12 s:2.3.1] LEV = 1 invokes the hypervisor.
        let hypercall = result.local_diagnostics.syscall_lev == Some(1);
        let mut kept_call = false;
        if result.yield_reason == YieldReason::Syscall && !refused {
            let (due, timer_due) = self.fire_events_due_by_commit();
            fired.0.extend(due);
            fired.1.extend(timer_due);
            // An event before the call can latch a run-stopping refusal.
            // Every caller stops the run at it, so the commit does not
            // dispatch the call.
            if self.landed_refusal().is_none() {
                if hypercall {
                    kept_call = self.hand_over_or_keep_call(result, source);
                } else {
                    self.dispatch_syscall(result, source);
                }
            }
        }
        // A store of the batch can queue the block that an SPE waits for.
        if batch_applied {
            self.find_segment_commands();
        }
        // Park before firing completions so a same-boundary DMA wake wins.
        // A refused batch discards the transfer the SPU would wait for.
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
        // The area of an SPU shows a parked step as a wait. What follows a
        // hypercall comes after it, so a kept one takes that work along.
        if batch_applied && !kept_call {
            let (due, timer_due) = self.follow_spu_areas(source, hypercall);
            fired.0.extend(due);
            fired.1.extend(timer_due);
        }
        self.epoch.advance();
        // A unit that this commit's dispatch woke, or whose reservation
        // this commit's writes cleared, resumes at this commit's tick. A
        // unit that a due event wakes resumes at the event's tick.
        self.wake_reservation_lost_waiters();
        self.registry.sync_clocks(self.time);
        let (mut due, mut timer_due) = fired;
        // The drained batch and the call can each change a device's line,
        // an outlet's binding or its pending byte. The source parked above,
        // so an event before the sample can end its wait.
        if batch_applied && !kept_call {
            let (earlier_due, earlier_timer_due) =
                self.sample_device_lines_after_earlier_events(source);
            due.extend(earlier_due);
            timer_due.extend(earlier_timer_due);
        }
        self.forget_risen_lines();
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
                self.find_segment_commands();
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
            let (now_due, now_timer_due) = self.fire_due_events(lowest.min(self.time));
            due.extend(now_due);
            timer_due.extend(now_timer_due);
            // The GPU commands that this commit starts come before the events
            // after its tick.
            self.advance_gpu_channels(source_space, batch_applied, effects, &due);
            let (later_due, later_timer_due) = self.fire_later_events(lowest);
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
        // consume the FIFO or complete a flip after either. The flip that
        // was pending at entry completes before the pass, so a flip that
        // the pass requests stays WAITING until the next commit.
        if !refused && self.landed_refusal().is_none() {
            if flip_pending_at_entry && self.rsx_flip.complete_pending_flip() {
                self.publish_flip_done_to_driver_info();
            }
            self.run_rsx_advance_pass();
            self.advance_gpu_channels(source_space, batch_applied, effects, &due);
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
        self.drain_invariant_breaks_of(Some(source), None);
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

    /// Gives the batch's stores and loads from `space` to the areas of SPUs,
    /// and returns the events that the commit fired ahead of them.
    ///
    /// An event due by the commit's tick, also one due at that tick, comes
    /// before these accesses of the batch to the area of an SPU:
    /// - a store;
    /// - a load that takes a message of an outbound mailbox.
    ///
    /// The store that ends an SPU event then also ends one that a transfer
    /// raised during the step. If an event latches a run-stopping refusal,
    /// no access of the batch reaches an SPU.
    #[inline]
    fn route_spu_area_stores_after_due_events(
        &mut self,
        space: AddressSpaceId,
        effects: &[Effect],
    ) -> FiredEvents {
        let mut fired = FiredEvents::default();
        if self.stores_to_spu_area(space, effects) {
            fired = self.fire_events_due_by_commit();
            if self.landed_refusal().is_some() {
                return fired;
            }
        }
        self.route_spu_area_stores(space, effects);
        fired
    }

    /// Fires each event due by this commit's tick, and returns the fired
    /// events.
    ///
    /// The commit calls it in two cases:
    /// - before it dispatches a system call or a hypercall;
    /// - before it gives the SPU behind an area a store, or a load that takes
    ///   a message of an outbound mailbox.
    ///
    /// An event due by the commit's tick takes effect at its own tick, so
    /// the call, the store or the load sees its result. For example, a paused
    /// thread whose decrementer deadline came first is running when the
    /// dispatch raises its plug. The commit's writes already landed, so a
    /// waiter whose reservation they cleared resumes at this commit's tick. An
    /// SPE also takes, at this tick, a segment command that those writes
    /// queued.
    ///
    /// An event stays due while the clock of another runnable unit is before
    /// it. The commit then keeps a hypercall until that event fired; see
    /// [`super::held_inputs`].
    fn fire_events_due_by_commit(&mut self) -> FiredEvents {
        self.wake_reservation_lost_waiters();
        self.registry.sync_clocks(self.time);
        self.find_segment_commands();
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

    /// Checks whether a FaultDriven step can use the fast commit path.
    ///
    /// The fast path still advances the epoch and notifies the scheduler.
    /// The RSX predicate must negate the full path's FIFO advance trigger,
    /// including a pending call with `get == put`.
    /// See [`Runtime::set_trivial_commit_fast_path`].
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
            && self.held_inputs.is_empty()
            && self.holds_no_mask_store()
            && !self.segment_event_is_due()
            && !self.display_event_is_due()
            && !self.storage_completion_is_due()
            && !self.device_action_is_due()
            && self.rsx_cursor.get() == self.rsx_cursor.put()
            && self.rsx_call_stack.is_empty()
            && !self.rsx_flip.pending()
            // A method that waits for lv1 can run when only unit clocks moved.
            && !self.gpu.waits_for_lv1()
            // A Raw SPU's step changes the state its window projects.
            && !self.lv2_host.raw_spu_units().any(|(_, raw)| raw == source)
            // The step of an SPU of a kernel run changes what its area shows.
            && self.spu_areas.spu_of(source).is_none()
            // A mailbox write emits no effect. LV2 serves the word an SPU
            // thread's step left in its interrupt mailbox only on the slow
            // path.
            && self
                .registry
                .get(source)
                .and_then(|unit| unit.out_mailboxes())
                .is_none_or(|mailboxes| mailboxes.out_intr_mbox.is_none())
    }

    /// Drops every unit's predecoded code over the bytes a committed batch wrote.
    ///
    /// The fanout's sibling-view copies go through `host_write`, which
    /// drops the code at each alias.
    fn invalidate_committed_code(&mut self, effects: &[Effect], rsx_label_base: u32) {
        let written = effects.iter().filter_map(|effect| match effect {
            Effect::RsxLabelWrite { offset, .. } | Effect::RsxReportTimerWrite { offset, .. } => {
                ByteRange::new(
                    cellgov_mem::GuestAddr::new(u64::from(rsx_label_base) + u64::from(*offset)),
                    4,
                )
            }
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
    /// fire, and before state-hash checkpoints emit. The writes and flip
    /// requests that the pass parses land in this pass, in FIFO order,
    /// so they land before the next step judges a guest atomic. The
    /// cursor changes land in this commit's state-hash checkpoint.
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
        let mut queued = Vec::new();
        let advance_outcome = crate::rsx::advance::rsx_advance(
            &self.memory,
            &iomap,
            &mut self.rsx_cursor,
            &mut self.rsx_sem_offsets,
            advance_label_base,
            &mut self.rsx_call_stack,
            &self.rsx_methods,
            &mut queued,
            self.time,
        );
        self.rsx_set_reference_dispatches = self
            .rsx_set_reference_dispatches
            .wrapping_add(u64::from(advance_outcome.set_references_dispatched));
        if advance_outcome.labels_refused != 0 {
            self.lv2_host.log_invariant_break(
                "dispatch.rsx_label_offset_refused",
                format_args!(
                    "the RSX advance pass refused {} label writes outside their method's \
                     block of the label area at base {advance_label_base:#010x}",
                    advance_outcome.labels_refused,
                ),
            );
        }
        if advance_outcome.labels_unaligned != 0 {
            self.lv2_host.log_invariant_break(
                "dispatch.rsx_semaphore_offset_unaligned",
                format_args!(
                    "the RSX advance pass refused {} semaphore releases at an offset \
                     that is not aligned for the release method",
                    advance_outcome.labels_unaligned,
                ),
            );
        }
        if advance_outcome.reports_unmodeled != 0 {
            self.lv2_host.log_invariant_break(
                "dispatch.rsx_report_location_unmodeled",
                format_args!(
                    "the RSX advance pass refused {} reports whose report DMA object is \
                     not the local report block, which is the only report location \
                     CellGov models",
                    advance_outcome.reports_unmodeled,
                ),
            );
        }
        self.land_rsx_advance_effects(&queued, advance_label_base);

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

    /// Lands advance-pass effects in FIFO order.
    ///
    /// Host writes clear reservations that cover the written bytes.
    /// [PPC-Book2 p:10 s:1.7.3.1] a store by another mechanism into the
    /// granule loses the reservation.
    ///
    /// The `rsx_driver_queue_flags` console capture shows that the flag word retains
    /// its bits when the later set-reference method lands.
    fn land_rsx_advance_effects(&mut self, queued: &[Effect], label_base: u32) {
        for effect in queued {
            match *effect {
                Effect::RsxLabelWrite { offset, value } => {
                    self.land_rsx_label_write(HostWriter::RsxMirror, label_base, offset, value);
                }
                Effect::RsxReportTimerWrite { offset, value } => {
                    self.land_rsx_label_write(
                        HostWriter::RsxReportTimer,
                        label_base,
                        offset,
                        value,
                    );
                }
                Effect::RsxFlipRequest { buffer_index } => {
                    self.rsx_flip.request_flip(buffer_index);
                }
                Effect::RsxDriverQueueFlags { .. } => {
                    self.land_driver_queue_flags(std::slice::from_ref(effect));
                }
                _ => self.lv2_host.log_invariant_break(
                    "dispatch.rsx_advance_effect_unsupported",
                    format_args!(
                        "the RSX advance pass queued a {:?} effect, which it has no \
                         landing for; the effect is dropped",
                        effect.kind(),
                    ),
                ),
            }
        }
    }

    /// Write `value` big-endian to the label at `offset` from
    /// `label_base`, as a host write by `writer`.
    ///
    /// A write that lands inside a shared view reaches every sibling view.
    ///
    /// The write counts in `rsx_label_writes_committed` before the
    /// address checks. When the label is outside the label area or
    /// guest memory, the pass drops the write and logs an invariant
    /// break.
    fn land_rsx_label_write(
        &mut self,
        writer: HostWriter,
        label_base: u32,
        offset: u32,
        value: u32,
    ) {
        self.rsx_label_writes_committed = self.rsx_label_writes_committed.wrapping_add(1);
        let Some(addr) = crate::commit::rsx_label_address(label_base, offset) else {
            self.lv2_host.log_invariant_break(
                "dispatch.rsx_label_write_outside_area",
                format_args!(
                    "RSX label write at offset {offset:#x} from base {label_base:#010x} \
                     leaves the label area; value {value:#010x} dropped",
                ),
            );
            return;
        };
        let landed = match ByteRange::new(cellgov_mem::GuestAddr::new(addr), 4) {
            Some(range) => self
                .host_write(
                    writer,
                    AddressSpaceId::BOOT,
                    range,
                    &value.to_be_bytes(),
                    None,
                )
                .map(|_| range)
                .map_err(|err| err.to_string()),
            None => Err("the range overflows".to_owned()),
        };
        match landed {
            // A label inside a shared view names the bytes of every sibling
            // view, so the write reaches them as a committed label write
            // does. The RSX has no `UnitId`, so no reservation is spared.
            Ok(range) => {
                self.fanout_committed_range(AddressSpaceId::BOOT, range, None);
            }
            Err(why) => self.lv2_host.log_invariant_break(
                "dispatch.rsx_label_write_failed",
                format_args!(
                    "RSX label write at offset {offset:#x} from base {label_base:#010x} \
                     (address {addr:#x}) failed: {why}; value {value:#010x} dropped",
                ),
            ),
        }
    }

    /// OR the bits of each driver-queue flag effect in `effects` into its
    /// head slot's flag word, in order.
    ///
    /// Before `sys_rsx_context_allocate` publishes a block, or for a slot
    /// past the slot count, there is no word to set. The runtime then
    /// drops the bits and logs an invariant break.
    fn land_driver_queue_flags(&mut self, effects: &[Effect]) {
        use cellgov_ps3_abi::lv2::rsx::driver_info;
        for effect in effects {
            let Effect::RsxDriverQueueFlags { slot, bits } = *effect else {
                continue;
            };
            let ctx = self.lv2_host.sys_rsx_context();
            let addr = ctx.driver_info_addr
                + (driver_info::HEAD_FLIP_FLAGS_OFFSET
                    + usize::from(slot) * driver_info::HEAD_STRIDE) as u32;
            // A slot at or past the slot count has no flag word in the
            // block.
            let has_word = ctx.allocated && usize::from(slot) < driver_info::DRIVER_QUEUE_SLOTS;
            let Some(word) = has_word.then(|| self.read_boot_u32(addr)).flatten() else {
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
            if let Err(err) = self.write_rsx_mirror_u32(addr, word | bits) {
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

    /// Returns the base for RSX label and report offsets.
    ///
    /// An allocated context supplies the reports address. Until then,
    /// [`Runtime::set_rsx_label_base`] supplies the base. Zero selects
    /// absolute offsets.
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

    /// Mirrors committed `SharedWriteIntent`s that cover a full `put` or `ref` word.
    ///
    /// Reads back committed bytes so overlapping writes match the final
    /// memory value. Runs before the FIFO advances. When consumption is
    /// enabled, the walker checks for a larger MMIO `get` before each advance
    /// through [`Self::catch_up_cursor_get_from_mmio`].
    ///
    /// The walker owns `get`, and the guest writes it only to seed the read
    /// position at FIFO bring-up. So this function does not mirror `get`: a
    /// guest `get` write during a walk would move the cursor backward.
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
        Effect::RsxLabelWrite { .. }
        | Effect::RsxReportTimerWrite { .. }
        | Effect::RsxDriverQueueFlags { .. } => None,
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
