//! [`Runtime::step`] -- select a unit, grant budget, run it to yield,
//! advance guest time, emit trace records.

use cellgov_event::UnitId;
use cellgov_exec::ExecutionContext;
use cellgov_time::{GuestTicks, InstructionCost};
use cellgov_trace::TraceRecord;

use crate::registry::RegisteredUnit;
use crate::runtime::state::Runtime;
use crate::runtime::trace_bridge::traced_barrier_kind;
use crate::runtime::trace_bridge::traced_effect_kind;
use crate::runtime::trace_bridge::traced_yield_reason;
use crate::runtime::types::{RuntimeMode, RuntimeStep, StepError};

/// What a PPE thread's step reads of the other PPE threads runnable at
/// its start.
struct PpeSiblings {
    count: u32,
    /// Their issue pressures merged by
    /// [`cellgov_exec::PpeIssuePressure::max`], with the issue interval
    /// only from those created before the thread that steps. With none
    /// runnable, only the data ERAT entries of the blocked thread that
    /// the thread that steps took entries from last
    /// ([`Runtime::blocked_derat`]).
    pressure: cellgov_exec::PpeIssuePressure,
    /// Whether one of them precedes the stepping thread in creation order.
    older: bool,
}

impl Runtime {
    /// True when a unit is runnable, or when one is parked and a queued
    /// DMA completion or timer deadline can wake it through the time
    /// warp.
    ///
    /// False is the sound half: [`Runtime::step`] then answers
    /// [`StepError::NoRunnableUnit`] or [`StepError::AllBlocked`], and
    /// the execution is maximal. True says a unit is there to run and
    /// no more than that. `step` keeps its own refusals --
    /// [`StepError::MaxStepsExceeded`],
    /// [`StepError::SchedulerNotReinstalled`],
    /// [`StepError::HypercallRefused`] and
    /// [`StepError::HostWriteUnsettled`] -- and a deadline that
    /// fires without waking anyone still ends in `AllBlocked`.
    ///
    /// A caller bounding a run reads this before it reports its own
    /// bound, so the bound it reports is one the work justified. The
    /// answer reads the registry the scheduler selects from rather than
    /// the installed scheduler: [`crate::Scheduler::select_next`]
    /// answers `None` where no unit is runnable, so a stale prescribed
    /// choice left over from the previous step cannot narrow it.
    ///
    /// It sits beside [`Runtime::step`] because it is a second reading
    /// of the question that function answers, and a wake source added
    /// there has to be added here.
    pub fn can_take_another_step(&self) -> bool {
        // A PPU thread off the PPE takes a hardware thread the next step
        // finds free.
        if self.registry.runnable_ids().next().is_some() || self.registry.any_off_core() {
            return true;
        }
        let any_blocked = self.registry.ids().any(|id| {
            self.registry.effective_status(id) == Some(cellgov_exec::UnitStatus::Blocked)
        });
        any_blocked
            && (self.dma_queue.next_event_time().is_some()
                || self.timer_wakes.peek_deadline().is_some())
    }

    /// Select a unit, grant budget, run it to yield, advance guest time.
    ///
    /// # Errors
    ///
    /// - [`StepError::SchedulerNotReinstalled`] -- a restore ran and no
    ///   [`Runtime::set_scheduler`] has followed it.
    /// - [`StepError::MaxStepsExceeded`] -- deadlock detector tripped.
    /// - [`StepError::NoRunnableUnit`] -- terminal stall (nothing can wake).
    /// - [`StepError::AllBlocked`] -- at least one unit parked, none runnable.
    /// - [`StepError::TimeOverflow`] -- the selected unit's clock plus
    ///   the step budget would pass `u64::MAX`. The check runs before
    ///   the unit runs, so the unit and the inputs queued for it are
    ///   unchanged. A unit whose cost overruns its budget can still pass
    ///   `u64::MAX` after it ran: the runtime drops that step and its
    ///   effects, and the unit keeps the state the run left.
    /// - [`StepError::HypercallRefused`] -- CellGov's hypervisor refused
    ///   a hypercall at an earlier commit.
    /// - [`StepError::HostWriteUnsettled`] -- an earlier host write changed
    ///   a DMA window that a register file cannot settle.
    ///
    /// Emitted effects are returned verbatim in [`RuntimeStep::result`];
    /// [`Runtime::commit_step`] drives the commit pipeline over them.
    /// Every call, a refused one included, closes the step the previous
    /// call returned, so that step's commit refuses.
    pub fn step(&mut self) -> Result<RuntimeStep, StepError> {
        // Every record describes this step from here on, so a refusal
        // leaves no value from an earlier step. The step-entry fire and
        // the time warp below land guest writes, so the clear also runs
        // ahead of both.
        self.clear_step_records();
        if self.scheduler_dirty_after_restore {
            return Err(StepError::SchedulerNotReinstalled);
        }
        if let Some(stop) = self.landed_refusal() {
            return Err(stop);
        }
        if self.steps_taken >= self.max_steps {
            return Err(StepError::MaxStepsExceeded);
        }

        // A PPU thread woken, parked or yielding since the last commit
        // changes which ones hold the PPE.
        self.place_ppe_threads();
        // A unit registered or woken since the last commit takes its
        // clock from that commit's tick.
        self.registry.sync_clocks(self.time);
        // A commit leaves an event unfired while a runnable unit's clock
        // is behind its tick. The event fires here once every runnable
        // clock reaches that tick.
        let lowest = match self.next_event_time() {
            Some(_) => self.registry.lowest_runnable_clock(),
            None => None,
        };
        if let Some(lowest) = lowest {
            let (due, timer_due) = self.fire_due_events(lowest);
            if !due.is_empty() || !timer_due.is_empty() {
                // A PPU thread these events woke takes a hardware thread
                // only by the placement rule.
                self.place_ppe_threads();
                self.registry.sync_clocks(self.time);
                self.emit_time_warp_trace(&due, &timer_due);
            }
        }
        // A decrementer wake that the step-entry fire asked of the
        // hypervisor can end in a refusal, and a DMA landing in a host
        // write that no register file settles. Each stops the run here.
        if let Some(stop) = self.landed_refusal() {
            return Err(stop);
        }

        let unit_id = self.select_or_warp()?;
        let start = self.registry.clock(unit_id);
        // A clock that cannot advance by the whole budget refuses here,
        // before the unit or its inputs change. The budget counts
        // instructions and the cost counts ticks, so a step can still
        // overrun it; the check after the run catches that.
        let budget_ticks: GuestTicks = InstructionCost::new(self.budget_per_step.raw()).into();
        if start.checked_add(budget_ticks).is_none() {
            return Err(StepError::TimeOverflow);
        }

        // The step-entry fire or a warp above can widen the set the
        // scheduler chose from, so record it here. The buffer comes back
        // through a recycling commit, so such a step costs no allocation
        // for it.
        let mut runnable = std::mem::take(&mut self.runnable_buf);
        runnable.clear();
        runnable.extend(self.registry.runnable_ids());
        let siblings = self.ppe_siblings(unit_id, &runnable);
        let ppe_pressure = self
            .registry
            .get(unit_id)
            .filter(|u| u.shares_ppe_issue())
            .map(|u| (unit_id, u.ppe_issue_pressure()));
        self.registry.clear_status_override(unit_id);
        // A unit that runs again left its stall, so a deadline its own
        // clock set for that stall wakes nothing.
        self.timer_wakes.cancel_unit_event(unit_id);

        if self.mode == RuntimeMode::FullTrace {
            self.trace.record(&TraceRecord::UnitScheduled {
                unit: unit_id,
                granted_budget: self.budget_per_step,
                time: start,
                epoch: self.epoch,
            });
        }

        // Memory borrow scoped to `run_until_yield` to enforce the
        // freeze-during-step rule.
        let entry_reservation = self
            .registry
            .get(unit_id)
            .and_then(|unit| unit.local_reservation());
        let received = self.registry.drain_receives(unit_id);
        let syscall_ret = self.registry.drain_syscall_return(unit_id);
        let reg_writes = self.registry.drain_register_writes(unit_id);
        let compare_fields = self.registry.drain_compare_fields(unit_id);
        let resumed = self.registry.take_resumed(unit_id);
        let mut effects_buf = std::mem::take(&mut self.effects_buf);
        effects_buf.clear();
        let mailbox_read = core::cell::Cell::new(false);
        let own_mailbox = cellgov_sync::MailboxId::new(unit_id.raw());
        let (result, retired) = {
            let unit_mem =
                crate::runtime::spaces::resolve_unit_memory(&self.memory, &self.spaces, unit_id);
            let ctx = if let Some(code) = syscall_ret {
                if reg_writes.is_empty() {
                    ExecutionContext::with_syscall_return(unit_mem, &received, code)
                } else {
                    ExecutionContext::with_syscall_return_and_regs(
                        unit_mem,
                        &received,
                        code,
                        &reg_writes,
                    )
                }
            } else {
                ExecutionContext::with_received(unit_mem, &received)
            };
            let (queued_commands, outstanding_tags) = self.unit_dma_view(unit_id);
            let (next_sequence, oldest_transfer) = self.mfc_transfer_view(unit_id);
            let (barrier_tags, queue_barrier) = self.dma_queue.issuer_barriers(unit_id);
            let unit_reservations = crate::runtime::spaces::resolve_unit_reservations(
                &self.reservations,
                &self.spaces,
                unit_id,
            );
            // A unit's own inbound mailbox shares its id. An empty
            // mailbox collects into a Vec that does not allocate.
            let inbound_mailbox: Vec<u32> = self
                .mailbox_registry
                .get(own_mailbox)
                .map_or_else(Vec::new, |mailbox| mailbox.iter().copied().collect());
            let ctx = ctx
                .with_reservations(unit_reservations)
                .with_current_tick(start)
                .with_time_base(self.time_base)
                .with_resumed(resumed)
                .with_compare_fields(compare_fields)
                .with_trace_per_step(self.mode != RuntimeMode::FaultDriven)
                .with_outstanding_dma_tags(outstanding_tags)
                .with_list_stall_tags(self.dma_queue.stall_notify_tags(unit_id))
                .with_dma_queue_occupancy(queued_commands)
                .with_dma_barriers(barrier_tags, queue_barrier)
                .with_mfc_transfer_view(next_sequence, oldest_transfer)
                .with_inbound_mailbox(&inbound_mailbox)
                .with_mailbox_read_flag(&mailbox_read)
                .with_ppe_siblings(siblings.count)
                .with_ppe_sibling_pressure(siblings.pressure)
                .with_ppe_older_sibling(siblings.older);
            let unit = self
                .registry
                .get_mut(unit_id)
                .expect("scheduler returned an id that is not in the registry");
            let res = unit.run_until_yield(self.budget_per_step, &ctx, &mut effects_buf);
            if let Some(tb) = unit.time_base_read() {
                self.time_base = self.time_base.max(tb);
            }
            let retired = if self.mode == RuntimeMode::FaultDriven {
                RetiredState::default()
            } else {
                RetiredState::drain(unit)
            };
            (res, retired)
        };
        let mailbox_read = (mailbox_read.get() && self.mailbox_registry.get(own_mailbox).is_some())
            .then_some(own_mailbox);
        self.record_retired_state(unit_id, retired);

        let advance: GuestTicks = result.consumed_cost.into();
        let time_after = start.checked_add(advance).ok_or(StepError::TimeOverflow)?;
        // The commit that follows stamps this step's effects with the
        // unit's clock at the end of the step.
        self.registry.set_clock(unit_id, time_after);
        self.time = time_after;
        self.steps_taken += 1;
        self.last_scheduled_unit = Some(unit_id);
        self.drain_provisional_reads_to_trace(unit_id);

        if let Some(tap) = self.tap.as_deref_mut() {
            // The drain above emptied the provisional-read log. A
            // reserved-region read by the observer would otherwise trace
            // at the next commit as a read by this step's unit. It would
            // also raise the run's provisional-read count.
            let step = self.steps_taken as u64;
            self.memory
                .with_reads_unlogged(|memory| tap.step(step, memory));
        }

        if self.mode == RuntimeMode::FullTrace {
            self.trace.record(&TraceRecord::StepCompleted {
                unit: unit_id,
                yield_reason: traced_yield_reason(
                    result.yield_reason,
                    result.local_diagnostics.syscall_lev,
                ),
                consumed_cost: result.consumed_cost,
                time_after,
            });

            for (sequence, effect) in effects_buf.iter().enumerate() {
                self.trace.record(&TraceRecord::EffectEmitted {
                    unit: unit_id,
                    sequence: sequence as u32,
                    kind: traced_effect_kind(effect),
                });
            }
        }
        if self.mode != RuntimeMode::FaultDriven {
            self.record_delivered_interrupt(unit_id, &result, time_after);
        }

        // Fresh empty Vec avoids allocating in the common zero-effects
        // FaultDriven case.
        self.effects_buf = Vec::new();
        self.step_serial = self.step_serial.wrapping_add(1);
        let token = super::StepToken::new(
            self.observations.step,
            unit_id,
            self.spaces.space_of(unit_id),
            self.step_serial,
        );
        self.pending_commit = Some(token);
        Ok(RuntimeStep {
            token,
            unit: unit_id,
            result,
            effects: effects_buf,
            time_after,
            epoch_after: self.epoch,
            runnable,
            ppe_pressure,
            entry_reservation,
            mailbox_read,
        })
    }

    /// Return the unit the scheduler selects. When every unit is
    /// blocked, warp time forward until a wake makes one runnable.
    ///
    /// The warp goes to the earlier of the next pending DMA completion
    /// and the next timer-wake deadline. Both firing paths wake their
    /// unit via set_status_override(Runnable) so the retry can schedule
    /// it. A fired deadline can wake nobody (a contended cond expiry
    /// re-parks its waiter on the mutex untimed), so the warp loops
    /// while a wake source remains instead of reporting a terminal
    /// AllBlocked with live future deadlines still queued. Each pass
    /// pops at least the queue head it warped to, so the loop
    /// terminates. A pass whose decrementer wake the hypervisor refuses
    /// stops the warp with [`StepError::HypercallRefused`]. A pass with a
    /// host write that no register file settles stops it with
    /// [`StepError::HostWriteUnsettled`].
    #[inline]
    fn select_or_warp(&mut self) -> Result<UnitId, StepError> {
        if let Some(id) = self.scheduler.select_next(&self.registry) {
            return Ok(id);
        }
        let any_blocked = self.registry.ids().any(|id| {
            self.registry.effective_status(id) == Some(cellgov_exec::UnitStatus::Blocked)
        });
        if !any_blocked {
            return Err(StepError::NoRunnableUnit);
        }
        loop {
            let Some(next_time) = self.next_event_time() else {
                return Err(StepError::AllBlocked);
            };
            self.time = next_time;
            let (due, timer_due) = self.fire_due_events(next_time);
            self.wake_reservation_lost_waiters();
            self.place_ppe_threads();
            self.registry.sync_clocks(self.time);
            self.emit_time_warp_trace(&due, &timer_due);
            if let Some(stop) = self.landed_refusal() {
                return Err(stop);
            }
            if let Some(id) = self.scheduler.select_next(&self.registry) {
                return Ok(id);
            }
        }
    }

    /// The refusal that an earlier commit or event landed, which stops
    /// every later step, or `None` when no such refusal is held.
    ///
    /// While the runtime holds the refusal, it starts no firing pass,
    /// dispatches no system call, and does not advance the RSX.
    pub fn landed_refusal(&self) -> Option<StepError> {
        if self.hypervisor.refusal().is_some() {
            return Some(StepError::HypercallRefused);
        }
        self.unsettled_host_write
            .map(|_| StepError::HostWriteUnsettled)
    }

    /// Record the interrupt the step of `unit_id` delivered, if any.
    fn record_delivered_interrupt(
        &mut self,
        unit_id: UnitId,
        result: &cellgov_exec::ExecutionStepResult,
        time: GuestTicks,
    ) {
        let (cellgov_exec::YieldReason::InterruptBoundary, Some(interrupt)) =
            (result.yield_reason, result.local_diagnostics.interrupt)
        else {
            return;
        };
        self.trace.record(&TraceRecord::InterruptDelivered {
            unit: unit_id,
            vector: interrupt.vector,
            srr0: interrupt.srr0,
            time,
        });
    }

    /// Turn the retired state a traced step drained from `unit_id` into
    /// trace records, in the order PpuStateHash, PpuStateFull,
    /// SpuStateHash, SpuStateFull with its SpuRegisters, Barrier, and
    /// hold its code events for the commit.
    #[inline]
    fn record_retired_state(&mut self, unit_id: UnitId, retired: RetiredState) {
        let RetiredState {
            ppu_hashes,
            ppu_full,
            spu_hashes,
            spu_full,
            barriers,
            code_events,
        } = retired;
        // The events wait for the step's commit, which replays them only
        // when the batch applies.
        self.code_coherence.stash(unit_id, code_events);
        // PpuStateHash and PpuStateFull pair by step index so the diff
        // printer matches a hash divergence with its full-state snapshot.
        for (pc, hash) in ppu_hashes {
            self.trace.record(&TraceRecord::PpuStateHash {
                step: self.per_step_index,
                pc,
                hash: cellgov_trace::StateHash::new(hash),
            });
            self.per_step_index += 1;
        }
        // The unit stamps each snapshot with its retirement counter at
        // capture, so mid-run windows keep true step attribution. For a
        // single unit traced from boot this equals the hash stream's
        // step index; with multiple traced units the hash stream
        // interleaves globally and snapshots match by (step, pc).
        for (step, pc, fingerprint) in ppu_full {
            let cellgov_exec::PpuFingerprint {
                gpr,
                lr,
                ctr,
                xer,
                cr,
                reservation_line,
                fpscr,
                vrsave,
                fpr,
                vr,
                vscr,
                supervisor,
            } = fingerprint;
            self.zoom_trace.record(&TraceRecord::PpuStateFull {
                step,
                pc,
                gpr,
                lr,
                ctr,
                xer,
                cr,
                reservation_line,
                fpscr,
                vrsave,
                fpr,
                vr,
                vscr,
                supervisor,
            });
        }
        // An SPU record names its unit and counts steps per unit, so a
        // hash and its full state pair by (unit, step).
        for (step, pc, hash) in spu_hashes {
            self.trace.record(&TraceRecord::SpuStateHash {
                unit: unit_id,
                step,
                pc,
                hash: cellgov_trace::StateHash::new(hash),
            });
        }
        for (step, pc, fingerprint) in spu_full {
            let cellgov_exec::SpuFingerprint {
                regs,
                fpscr,
                lslr,
                interrupts_enabled,
                srr0,
                reservation_line,
            } = fingerprint;
            self.zoom_trace.record(&TraceRecord::SpuStateFull {
                unit: unit_id,
                step,
                pc,
                fpscr,
                lslr,
                interrupts_enabled,
                srr0,
                reservation_line,
            });
            for (block, chunk) in regs.as_chunks::<16>().0.iter().enumerate() {
                let mut block_regs = [0u128; 16];
                block_regs.copy_from_slice(chunk);
                self.zoom_trace.record(&TraceRecord::SpuRegisters {
                    unit: unit_id,
                    step,
                    first: (block * 16) as u8,
                    regs: block_regs,
                });
            }
        }
        for barrier in barriers {
            self.trace.record(&TraceRecord::Barrier {
                unit: unit_id,
                pc: barrier.pc,
                kind: traced_barrier_kind(barrier.kind),
            });
        }
    }

    /// The PPE threads other than `unit` in the runnable set the step
    /// starts from, as [`PpeSiblings`] counts them; none when `unit` is
    /// not a PPE thread.
    ///
    /// [CBE-Handbook p:754 s:A.6.1] the threads take dispatch in turn, a
    /// thread every other cycle.
    ///
    /// [CBE-Handbook p:301 s:10.2.3.1] the threads share the issue stall
    /// point: a stall at IS2 stalls both threads.
    ///
    /// [CBE-Handbook p:310 s:10.5] with `TSCR[DISP_CNT]` = 1 and unequal
    /// `TSRL[TP]` priorities, the higher-priority thread gets the dispatch
    /// slot whenever it can use it. The handbook does not say which thread
    /// LV2 gives the higher one. In the `ppu_issue_priority` capture a
    /// thread created after the primary issues as the lower-priority one
    /// at an LV2 priority below, equal to and above the primary's, so the
    /// order is the threads' creation order. The issue interval of the
    /// largest pressure comes only from siblings created before `unit`.
    fn ppe_siblings(&self, unit: UnitId, runnable: &[UnitId]) -> PpeSiblings {
        let ppe = |id: UnitId| self.registry.get(id).filter(|u| u.shares_ppe_issue());
        let mut view = PpeSiblings {
            count: 0,
            pressure: cellgov_exec::PpeIssuePressure::NONE,
            older: false,
        };
        if ppe(unit).is_none() {
            return view;
        }
        for &id in runnable.iter().filter(|&&id| id != unit) {
            let Some(sibling) = ppe(id) else {
                continue;
            };
            view.count = view.count.saturating_add(1);
            let mut p = sibling.ppe_issue_pressure();
            p.derat_source = Some(id);
            // Units take ids in the order they are created.
            if id > unit {
                p.issue_interval = 0;
            } else {
                view.older = true;
            }
            view.pressure = view.pressure.max(p);
        }
        if view.count == 0 {
            view.pressure = self.blocked_derat(unit);
        }
        view
    }

    /// The data ERAT entries of the PPE thread that `unit` took entries
    /// from last, now that no sibling is runnable; no entries when that
    /// thread is not a registered PPE thread.
    ///
    /// [CBE-Handbook p:82 s:4.2.4.2] the ERATs replace by a 1-bit least
    /// recently used policy. A blocked thread's entries stay in the shared
    /// data ERAT. The receiving thread takes the lookups of the blocked
    /// thread's last step now, so the change it sees when that thread wakes
    /// holds only later lookups.
    fn blocked_derat(&self, unit: UnitId) -> cellgov_exec::PpeIssuePressure {
        let blocked = self
            .registry
            .get(unit)
            .and_then(|u| u.ppe_derat_source())
            .filter(|&id| id != unit)
            .and_then(|id| {
                let sibling = self.registry.get(id).filter(|u| u.shares_ppe_issue())?;
                Some((id, sibling.ppe_issue_pressure().derat))
            });
        match blocked {
            Some((id, derat)) => cellgov_exec::PpeIssuePressure {
                derat,
                derat_source: Some(id),
                ..cellgov_exec::PpeIssuePressure::NONE
            },
            None => cellgov_exec::PpeIssuePressure::NONE,
        }
    }

    /// Empty every record a step and its commit publish about that step,
    /// stamp them with the index of the next step, and leave no step to
    /// commit.
    pub(super) fn clear_step_records(&mut self) {
        self.observations.reset(self.next_step_index());
        self.pending_commit = None;
    }

    /// The index the next [`Runtime::step`] that runs a unit carries.
    pub(super) fn next_step_index(&self) -> super::StepIndex {
        super::StepIndex::new(self.steps_taken as u64)
    }

    /// Trace the reserved-zero reads every address space logged since
    /// the previous drain, attributed to `unit` at the current step.
    ///
    /// Drained in every mode so the per-memory log never outlives one
    /// step; recorded only when the run is tracing.
    pub(super) fn drain_provisional_reads_to_trace(&mut self, unit: UnitId) {
        let mut reads = Vec::new();
        for (_, mem) in self.address_spaces() {
            reads.extend(mem.drain_provisional_reads());
        }
        if self.mode == RuntimeMode::FaultDriven {
            return;
        }
        let step = self.steps_taken as u64;
        for read in reads {
            self.trace.record(&TraceRecord::ReservedRegionRead {
                unit,
                step,
                addr: read.addr,
                len: read.len,
                hits: read.hits,
            });
        }
    }
}

/// The retired state a traced step drains from its unit.
#[derive(Default)]
struct RetiredState {
    ppu_hashes: Vec<(u64, u64)>,
    ppu_full: Vec<(u64, u64, cellgov_exec::PpuFingerprint)>,
    spu_hashes: Vec<(u64, u64, u64)>,
    spu_full: Vec<(u64, u64, cellgov_exec::SpuFingerprint)>,
    barriers: Vec<cellgov_exec::RetiredBarrier>,
    code_events: Vec<cellgov_exec::CodeEvent>,
}

impl RetiredState {
    /// Drain every retired-state log of `unit`.
    #[inline]
    fn drain(unit: &mut dyn RegisteredUnit) -> Self {
        Self {
            ppu_hashes: unit.drain_retired_state_hashes(),
            ppu_full: unit.drain_retired_state_full(),
            spu_hashes: unit.drain_retired_spu_state_hashes(),
            spu_full: unit.drain_retired_spu_state_full(),
            barriers: unit.drain_barriers(),
            code_events: unit.drain_code_events(),
        }
    }
}

#[cfg(test)]
#[path = "tests/ppe_order_tests.rs"]
mod ppe_order_tests;

#[cfg(test)]
#[path = "tests/ppe_older_sibling_tests.rs"]
mod ppe_older_sibling_tests;

#[cfg(test)]
#[path = "tests/ppe_blocked_sibling_tests.rs"]
mod ppe_blocked_sibling_tests;

#[cfg(test)]
#[path = "tests/time_overflow_tests.rs"]
mod time_overflow_tests;

#[cfg(test)]
#[path = "tests/pre_select_fire_tests.rs"]
mod pre_select_fire_tests;

#[cfg(test)]
#[path = "tests/step_record_clear_tests.rs"]
mod step_record_clear_tests;

#[cfg(test)]
#[path = "tests/runnable_recycle_tests.rs"]
mod runnable_recycle_tests;

#[cfg(test)]
#[path = "tests/step_index_tests.rs"]
mod step_index_tests;

#[cfg(test)]
#[path = "tests/time_base_handoff_tests.rs"]
mod time_base_handoff_tests;
