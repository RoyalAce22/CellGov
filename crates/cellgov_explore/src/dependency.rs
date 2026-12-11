//! Conservative dependency analysis for schedule exploration.
//!
//! [`StepFootprint`] holds the shared resources one step touched, and
//! [`StepFootprint::conflicts`] answers whether a swap of two steps
//! could change what either observes. The answer over-approximates
//! [FlanaganGodefroid2005 p:3 s:2.2]: a false dependency costs
//! exploration budget alone. A faulted step
//! records no footprint: the commit discards its batch and every driver
//! stops there, so it is not an event. An order in which the step does
//! not fault records its read instead
//! (`tests/fault_decided_by_a_write.rs`).
//!
//! Six kinds of shared state reach no footprint, so two steps that
//! interact only through one of them prune when they should not:
//!
//! - The deadline a timer wake carries (`tests/timer_deadline.rs`,
//!   which records that the cover stays whole anyway). A wake is not a
//!   step: it changes which unit is runnable, and each effect the woken
//!   unit then commits is an ordinary event. The memory an expiring wait
//!   writes, such as an event flag's pattern, lands as a host write that
//!   [`StepFootprint::note_host_writes`] records. The clock's
//!   other readers reach [`StepFootprint::reads_clock`] and
//!   [`StepFootprint::inflight_dma_ranges`]. A timer wake of a PPE
//!   thread also moves the other PPE threads' sibling count, and it
//!   fires between steps, so no [`StepFootprint::ppe_status_changes`]
//!   records it.
//! - The RSX FIFO advance pass's cursor and call stack, and the flip
//!   state that an `RsxFlipRequest` sets, from the advance pass or from
//!   the `sys_rsx_context_attribute` flip. The pass's MMIO mirrors,
//!   labels and driver-queue flag words land as host writes, which do
//!   reach [`StepFootprint::note_host_writes`].
//! - A DMA completion's wake of its issuer, which the commit applies
//!   as a status override and no `WakeUnit` effect carries. The park
//!   the wake ends does reach [`StepFootprint::wait_units`].
//! - An LV2 handler's park of its caller and the wake that ends it.
//!   The one park a workload here reaches is the spawn's staged pass
//!   (`tests/child_init_window.rs`), which every driver refuses with
//!   [`crate::util::StopReason::ChildInitUnserved`]; the parks the
//!   sync and timer handlers take reach no footprint and no refusal.
//! - A thread-group end that finishes other units. The commit applies
//!   each finish as a status override that no effect carries. Two
//!   calls end a group this way:
//!   - a group terminate from a PPU
//!   - a group exit from one of the group's SPUs
//! - A Raw SPU's interrupt status and `SPU_Cfg` in the LV2 table. Two
//!   calls change this state and reach no footprint:
//!   - `sys_raw_spu_set_int_stat`, which clears the status bits a Raw
//!     SPU's step latches
//!   - `sys_raw_spu_set_spu_cfg`, which sets the mode of a signal store
//!     through the window

use cellgov_effects::Effect;
use cellgov_exec::YieldReason;
use cellgov_mem::{ByteRange, GuestAddr};
use cellgov_sync::{BarrierId, MailboxId, SignalId, RESERVATION_LINE_BYTES};

/// The runtime's observations belong to a step other than the one a
/// footprint was asked to record.
///
/// A driver that steps again between a step's commit and
/// [`StepFootprint::note_commit`] gets this refusal. The index alone
/// does not catch a call made before the commit, or after a restore to
/// a snapshot taken before the step: both find the step's own index
/// over empty records.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("the runtime's observations are of step {observed} and the committed step is {committed}")]
pub struct StaleObservations {
    /// The step the runtime's observations belong to.
    pub observed: cellgov_core::StepIndex,
    /// The step the caller committed.
    pub committed: cellgov_core::StepIndex,
}

/// Shared resources one execution step accessed.
///
/// Build via [`StepFootprint::from_step`], which reads the whole step.
/// [`StepFootprint::from_effects`] reads the effect list alone and
/// records no park the step result carries.
#[derive(Debug, Clone, Default)]
pub struct StepFootprint {
    /// Byte ranges written via `SharedWriteIntent` or `ConditionalStore`.
    pub shared_writes: Vec<ByteRange>,
    /// Byte ranges read via `SharedReadIntent`.
    pub shared_reads: Vec<ByteRange>,
    /// Mailboxes sent to.
    pub mailbox_sends: Vec<MailboxId>,
    /// Mailboxes read from.
    pub mailbox_receives: Vec<MailboxId>,
    /// Mailboxes whose occupancy the step read without taking a
    /// message: the unit's own inbound mailbox, when the step asked for
    /// its count. An SPU asks at the start of every step.
    pub mailbox_counts: Vec<MailboxId>,
    /// Ranges a transfer writes at completion: a put's destination.
    ///
    /// A get lands in its issuer's local store, which is not committed
    /// memory, so a get adds nothing here.
    pub dma_writes: Vec<ByteRange>,
    /// Ranges a transfer reads at completion: the main-storage source
    /// of a transfer no inline payload carries.
    ///
    /// A put from local store reads
    /// [`StepFootprint::dma_local_stores`] instead.
    pub dma_reads: Vec<ByteRange>,
    /// Local-store ranges the transfers this step queued read or write
    /// at completion, each with the unit that owns it: a get's
    /// destination and a put's source, in the issuer's local store.
    ///
    /// [`StepFootprint::note_inflight`] records the end in another
    /// unit's local store, which a transfer through the SPU thread
    /// window reaches, as an in-flight range.
    pub dma_local_stores: Vec<(cellgov_event::UnitId, ByteRange)>,
    /// Signals updated.
    pub signal_updates: Vec<SignalId>,
    /// Mailbox wait targets.
    pub wait_mailboxes: Vec<MailboxId>,
    /// Signal wait targets.
    pub wait_signals: Vec<SignalId>,
    /// Barrier wait targets.
    pub wait_barriers: Vec<BarrierId>,
    /// Units explicitly woken.
    pub wake_targets: Vec<cellgov_event::UnitId>,
    /// Units this step's effects can park.
    ///
    /// A wake names the parked unit, so the pipeline keys a wait by its
    /// source. A receive attempt belongs here too: an empty mailbox
    /// parks its source.
    pub wait_units: Vec<cellgov_event::UnitId>,
    /// Units whose signal-notification register this step wrote.
    ///
    /// The unit reads its registers in steps that emit nothing, so a
    /// write conflicts with every step of that unit, and with another
    /// write to it: a register that overwrites keeps the later value.
    pub signal_writes: Vec<cellgov_event::UnitId>,
    /// Local-store ranges this step's effects read or wrote in another
    /// processor's name, each with the unit that owns the local store.
    ///
    /// The owner's own loads and stores emit nothing, so an access
    /// conflicts with every step of the owner, and with any other access
    /// or transfer end on the same bytes.
    pub local_store_accesses: Vec<(cellgov_event::UnitId, ByteRange)>,
    /// 128-byte-aligned line addresses touched by a `ReservationAcquire`.
    ///
    /// A cross-unit write overlapping the line clears the reservation
    /// and flips the next conditional-store verdict, so the pair
    /// conflicts.
    pub reservation_lines: Vec<u64>,
    /// The line the unit held a reservation on as the step began.
    ///
    /// The step reads the committed entry for it before its first
    /// instruction, and an SPU raises the reservation lost event when a
    /// store removed it. So a cross-unit write covering the line
    /// conflicts with the step, which emits nothing naming the line.
    /// [`StepFootprint::note_commit`] sets it.
    pub held_reservation_lines: Vec<u64>,
    /// What every transfer in flight during this step touches at its
    /// landing: a put's destination, and the source of one no inline
    /// payload carries.
    ///
    /// A transfer lands once no runnable unit's clock is below its
    /// completion tick, so a step taken during a flight moves the
    /// landing relative to every other step. A step taken before the
    /// enqueue moves the enqueue and the landing alike, and needs no
    /// record.
    pub inflight_dma_ranges: Vec<ByteRange>,
    /// Local-store ranges the transfers in flight during this step read
    /// or write at completion, each with the unit that owns it.
    ///
    /// The issuer's end of a transfer this step queued is not here: the
    /// step's own instructions all run before the commit that queues it.
    pub inflight_local_stores: Vec<(cellgov_event::UnitId, ByteRange)>,
    /// The unit that stepped, whose local store, if it has one, the
    /// step's own loads and stores reach.
    ///
    /// Those accesses reach no footprint, so the relation reads the step
    /// as touching every byte of its unit's local store: against a
    /// landing in flight during the step itself, or during the other
    /// step of a pair. [`StepFootprint::note_commit`] sets it.
    pub local_store_owner: Option<cellgov_event::UnitId>,
    /// Whether the step read the guest clock.
    ///
    /// A unit's clock moves by its own steps and jumps to the tick of
    /// whatever wakes it, so another unit's order against a wake decides
    /// the value this step read. A reader therefore conflicts with every
    /// step, whatever either of them touched. Where no wake reaches the
    /// reader the pair is independent, and the clause is wider than it
    /// needs to be there.
    ///
    /// These steps set it:
    ///
    /// - a PPU step whose result depends on the clock, such as one that
    ///   reads the time base with `mftb` or `mftbu`;
    /// - an SPU step whose result depends on the tick it ran at:
    ///   - a read of a running decrementer;
    ///   - a decrementer write;
    ///   - the first step of a running count;
    ///   - a step whose sample crosses zero;
    ///   - a mask write or acknowledgment while the decrementer event can
    ///     still rise;
    ///   - an event read or interrupt check while that event is enabled
    ///     and can still rise;
    ///   - an acknowledgment that stops the count;
    /// - a step during which an LV2 handler, a hypercall answer or an RSX
    ///   report record's timer wrote guest memory
    ///   ([`StepFootprint::note_host_writes`]).
    ///
    /// The clause pairs on the read. The guest can store the value
    /// anywhere, and nothing tracks it from the register to a store.
    pub reads_clock: bool,
    /// The PPE thread that stepped, whose cost read how many other PPE
    /// threads were runnable as the step began.
    ///
    /// A runnable sibling holds issue after each of the thread's
    /// dispatch groups, so the step's ticks depend on the other PPE
    /// threads' status. While one is runnable the batch also ends at a
    /// grid line of the thread's own clock, so the count decides which
    /// instructions the step retires. The step reads no sibling's clock.
    /// A wake sets the thread's clock to its waker's tick, and the thread
    /// steps no earlier than that tick. [`StepFootprint::note_commit`]
    /// sets it.
    pub ppe_sibling_reader: Option<cellgov_event::UnitId>,
    /// The PPE threads whose runnable status this step changed: a park,
    /// a wake, a creation or a finish.
    ///
    /// [`StepFootprint::note_commit`] compares the runnable set the step
    /// began from with each thread's status after its commit.
    pub ppe_status_changes: Vec<cellgov_event::UnitId>,
    /// The PPE thread this step ran, when the step changed that thread's
    /// issue pressure.
    ///
    /// A sibling's pressure adds cycles to each of a thread's
    /// instructions, so a PPE thread's step reads it.
    /// [`StepFootprint::note_commit`] sets it.
    pub ppe_pressure_changer: Option<cellgov_event::UnitId>,
}

impl StepFootprint {
    /// Extract a footprint from one whole step.
    ///
    /// Adds the park a [`YieldReason::DmaWait`] or
    /// [`YieldReason::ChannelStall`] result carries, which no effect
    /// names and [`StepFootprint::from_effects`] misses.
    pub fn from_step(
        unit: cellgov_event::UnitId,
        yielded: YieldReason,
        effects: &[Effect],
    ) -> Self {
        let mut fp = Self::from_effects(effects);
        if yielded.parks_without_an_effect() {
            fp.wait_units.push(unit);
        }
        fp
    }

    /// Add what the step's commit did to the footprint its effects gave.
    ///
    /// Call it directly after `commit_step`, with the step that ran and
    /// `runnable`, the set its scheduler chose from (`RuntimeStep::runnable`
    /// before a recycling commit empties it).
    /// The order inside is fixed: [`StepFootprint::expand_aliases`]
    /// widens the ranges already recorded and no others, and
    /// [`StepFootprint::note_host_writes`] widens its own ranges through
    /// the space each landed in, which need not be the stepping unit's
    /// (see `HostWrite::space`).
    ///
    /// # Errors
    ///
    /// [`StaleObservations`] when the runtime's observations belong to a
    /// step other than `step`. The footprint is then unchanged.
    pub fn note_commit(
        &mut self,
        rt: &cellgov_core::Runtime,
        step: &cellgov_core::RuntimeStep,
        runnable: &[cellgov_event::UnitId],
    ) -> Result<(), StaleObservations> {
        let observed = rt.observations().step;
        if observed != step.token.index() {
            return Err(StaleObservations {
                observed,
                committed: step.token.index(),
            });
        }
        let unit = step.unit;
        self.mailbox_counts.extend(step.mailbox_read);
        self.note_inflight(rt);
        self.local_store_owner = Some(unit);
        self.note_ppe_siblings(rt, step, runnable);
        self.held_reservation_lines.extend(step.entry_reservation);
        self.note_lv2_effects(rt);
        // A Raw SPU's state reached through its window or its PU
        // interrupt mailbox is local state its own steps read.
        self.local_store_accesses
            .extend(&rt.observations().problem_state_accesses);
        self.expand_aliases(rt, unit);
        self.note_host_writes(rt);
        Ok(())
    }

    /// Record whether the stepping unit read the PPE sibling count, and
    /// which PPE threads the step moved into or out of the runnable set.
    ///
    /// Call it after the step's commit and before the next step, which
    /// may fire due events at entry or in the time warp and wake units
    /// no step of its own wakes.
    fn note_ppe_siblings(
        &mut self,
        rt: &cellgov_core::Runtime,
        step: &cellgov_core::RuntimeStep,
        before: &[cellgov_event::UnitId],
    ) {
        let unit = step.unit;
        let registry = rt.registry();
        let is_ppe =
            |id: cellgov_event::UnitId| registry.get(id).is_some_and(|u| u.shares_ppe_issue());
        if is_ppe(unit) {
            self.ppe_sibling_reader = Some(unit);
        }
        if let Some((ran, pressure)) = step.ppe_pressure {
            let after = registry.get(ran).map(|u| u.ppe_issue_pressure());
            if ran == unit && after != Some(pressure) {
                self.ppe_pressure_changer = Some(unit);
            }
        }
        for id in registry.ids().filter(|&id| is_ppe(id)) {
            let now = registry.effective_status(id) == Some(cellgov_exec::UnitStatus::Runnable);
            if now != before.contains(&id) {
                self.ppe_status_changes.push(id);
            }
        }
    }

    /// Widen every range category to the sibling views it aliases.
    ///
    /// An access through one view of a shared mapping reaches every
    /// sibling view's bytes, and a unit that reads a view which aliases
    /// a DMA landing sees the landing. A range recorded after this call
    /// stays unwidened; [`StepFootprint::note_commit`] fixes the order.
    pub fn expand_aliases(&mut self, rt: &cellgov_core::Runtime, unit: cellgov_event::UnitId) {
        for category in [
            &mut self.shared_writes,
            &mut self.shared_reads,
            &mut self.dma_writes,
            &mut self.dma_reads,
            &mut self.inflight_dma_ranges,
        ] {
            let aliases: Vec<ByteRange> = category
                .iter()
                .flat_map(|range| rt.shared_alias_ranges(unit, *range))
                .collect();
            category.extend(aliases);
        }
    }

    /// Record the transfers in flight during this step.
    ///
    /// Call it after the step's commit: that commit fires a due
    /// transfer, and one it fired was in flight for the step.
    ///
    /// `Runtime::step` also fires due transfers itself, in two phases:
    /// at step entry before the scheduler selects a unit, and in the
    /// all-blocked time warp. A transfer either phase fires reaches
    /// neither list (`StepObservations::dma_completions`) and needs to
    /// reach neither. Every step it was in flight for read it out of the queue
    /// at that step's commit, and the step that fires it runs after the
    /// bytes landed.
    pub fn note_inflight(&mut self, rt: &cellgov_core::Runtime) {
        let queued = rt.dma_queue().pending();
        let fired = rt
            .observations()
            .dma_completions
            .iter()
            .map(|(completion, payloaded)| (completion, *payloaded));
        // One queued end per transfer this step queued is its own, and
        // an identical one an earlier step queued stays in flight.
        let mut own = self.dma_local_stores.clone();
        for (completion, payloaded) in queued.chain(fired) {
            for end in rt.dma_local_store_ends(completion) {
                match own.iter().position(|queued| *queued == end) {
                    Some(at) => {
                        own.swap_remove(at);
                    }
                    None => self.inflight_local_stores.push(end),
                }
            }
            // The main-storage ends. See the doc on `dma_reads` for the
            // payloaded put.
            let request = completion.request();
            self.inflight_dma_ranges
                .extend(request.main_storage_write());
            self.inflight_dma_ranges
                .extend(request.main_storage_read(payloaded));
        }
    }

    /// Record what an LV2 handler did during this step.
    ///
    /// Call it after the step's commit, which runs the dispatch. The
    /// step's own effect list names none of a handler's effects
    /// (`StepObservations::lv2_effects`), so without this a syscall reaches
    /// the relation as a step that touched nothing.
    ///
    /// `Runtime::apply_lv2_effects` releases the target's park with a
    /// handler's mailbox send, and the mailbox clause pairs a send with
    /// a receive attempt alone. So the send is also recorded as the
    /// wake it performs.
    pub fn note_lv2_effects(&mut self, rt: &cellgov_core::Runtime) {
        let lv2_effects = &rt.observations().lv2_effects;
        self.merge(Self::from_effects(lv2_effects));
        for effect in lv2_effects {
            if let Effect::MailboxSend { mailbox, .. } = effect {
                // The target the release names: the unit whose raw id
                // is the mailbox's. Recording the wake whatever parked
                // the target only adds conflicts.
                self.wake_targets
                    .push(cellgov_event::UnitId::new(mailbox.raw()));
            }
        }
    }

    /// The exhaustive destructure makes a new field a compile error here.
    fn merge(&mut self, other: Self) {
        let Self {
            shared_writes,
            shared_reads,
            mailbox_sends,
            mailbox_receives,
            mailbox_counts,
            dma_writes,
            dma_reads,
            dma_local_stores,
            signal_updates,
            wait_mailboxes,
            wait_signals,
            wait_barriers,
            wake_targets,
            wait_units,
            signal_writes,
            local_store_accesses,
            reservation_lines,
            held_reservation_lines,
            inflight_dma_ranges,
            inflight_local_stores,
            local_store_owner,
            reads_clock,
            ppe_sibling_reader,
            ppe_status_changes,
            ppe_pressure_changer,
        } = other;
        self.shared_writes.extend(shared_writes);
        self.shared_reads.extend(shared_reads);
        self.mailbox_sends.extend(mailbox_sends);
        self.mailbox_receives.extend(mailbox_receives);
        self.mailbox_counts.extend(mailbox_counts);
        self.dma_writes.extend(dma_writes);
        self.dma_reads.extend(dma_reads);
        self.dma_local_stores.extend(dma_local_stores);
        self.signal_updates.extend(signal_updates);
        self.wait_mailboxes.extend(wait_mailboxes);
        self.wait_signals.extend(wait_signals);
        self.wait_barriers.extend(wait_barriers);
        self.wake_targets.extend(wake_targets);
        self.wait_units.extend(wait_units);
        self.signal_writes.extend(signal_writes);
        self.local_store_accesses.extend(local_store_accesses);
        self.reservation_lines.extend(reservation_lines);
        self.held_reservation_lines.extend(held_reservation_lines);
        self.inflight_dma_ranges.extend(inflight_dma_ranges);
        self.inflight_local_stores.extend(inflight_local_stores);
        self.local_store_owner = self.local_store_owner.or(local_store_owner);
        self.reads_clock |= reads_clock;
        self.ppe_sibling_reader = self.ppe_sibling_reader.or(ppe_sibling_reader);
        self.ppe_status_changes.extend(ppe_status_changes);
        self.ppe_pressure_changer = self.ppe_pressure_changer.or(ppe_pressure_changer);
    }

    /// Record the host writes that landed during this step.
    ///
    /// Call it after the step's commit. Each write becomes this step's
    /// own [`StepFootprint::shared_writes`], widened through the space
    /// it landed in: the bytes land at this step, and this step's
    /// position decides them. The record reaches back to the step's
    /// start, so it also holds what the step-entry fire and the
    /// all-blocked time warp wrote. A landing either phase fires is the
    /// in-flight set's, on the argument [`StepFootprint::note_inflight`]
    /// makes.
    pub fn note_host_writes(&mut self, rt: &cellgov_core::Runtime) {
        for write in &rt.observations().host_writes {
            let record = |fp: &mut Self, write: &cellgov_core::HostWrite| {
                fp.shared_writes.push(write.range);
                fp.shared_writes
                    .extend(rt.shared_alias_ranges_in(write.space, write.range));
            };
            match write.writer {
                // The dispatch holds the tick it ran at, and a handler
                // can land a tick-derived value anywhere in these bytes
                // (the `sys_time_get_current_time` out parameters are
                // one). So an LV2 write reads the clock, on the argument
                // [`StepFootprint::reads_clock`] makes for `mftb`. A
                // hypercall answer also holds the tick it ran at, so a
                // hypervisor write reads the clock too.
                // A report record's timer holds the tick of the commit
                // that lands it.
                cellgov_trace::HostWriter::Lv2Effect
                | cellgov_trace::HostWriter::SyscallOutParam
                | cellgov_trace::HostWriter::WakeContinuation
                | cellgov_trace::HostWriter::Hypervisor
                | cellgov_trace::HostWriter::RsxReportTimer => {
                    record(self, write);
                    self.reads_clock = true;
                }
                // A new view's seed copy carries the segment's bytes,
                // which no tick reaches. The RSX mirrors carry the
                // cursor's, the flip model's and the driver-queue flag
                // bits, and the semaphore labels. The advance pass
                // belongs to no unit's step, but its writes land inside
                // one commit, whose step's position decides when a
                // poller sees them.
                // A problem-state projection carries the Raw SPU's own
                // registers and local store, which no tick reaches.
                cellgov_trace::HostWriter::SharedViewSeed
                | cellgov_trace::HostWriter::RsxMirror
                | cellgov_trace::HostWriter::SpuProblemState => {
                    record(self, write);
                }
                // A landing is already the in-flight set's, which holds
                // it for every step of the flight rather than for the
                // one commit that fired it.
                cellgov_trace::HostWriter::DmaCompletion => {}
                // `expand_aliases` widens each access to its sibling
                // views, so a fanout's target range is already paired
                // against whatever reads or writes it.
                cellgov_trace::HostWriter::SharedViewFanout => {}
                // The runtime publishes no placement.
                cellgov_trace::HostWriter::Placement => {}
            }
        }
    }

    /// Extract a footprint from the effects emitted in one step.
    ///
    /// `FaultRaised` and `TraceMarker` carry no guest state.
    /// The FIFO advance pass lands `RsxLabelWrite`,
    /// `RsxReportTimerWrite` and `RsxDriverQueueFlags` itself, as host
    /// writes that [`StepFootprint::note_host_writes`] records. `RsxFlipRequest`
    /// also comes from the `sys_rsx_context_attribute` flip, through
    /// [`StepFootprint::note_lv2_effects`]. The flip state it sets
    /// reaches no footprint.
    ///
    /// [`StepFootprint::from_step`] adds the park.
    pub fn from_effects(effects: &[Effect]) -> Self {
        let mut fp = Self::default();
        for effect in effects {
            match effect {
                Effect::SharedWriteIntent { range, .. } => {
                    fp.shared_writes.push(*range);
                }
                Effect::SharedReadIntent { range, .. } => {
                    fp.shared_reads.push(*range);
                }
                Effect::ClockRead { .. } => {
                    fp.reads_clock = true;
                }
                Effect::MailboxSend { mailbox, .. } => {
                    fp.mailbox_sends.push(*mailbox);
                }
                Effect::MailboxReceiveAttempt { mailbox, source } => {
                    fp.mailbox_receives.push(*mailbox);
                    // The footprint is built before the pop decides, so
                    // every attempt records the park it may take.
                    fp.wait_units.push(*source);
                }
                // An invalid command moves no bytes. The exception it raises
                // orders the issuer's later transfers, and the in-flight
                // ranges hold that order.
                Effect::MfcInvalidCommand { .. } => {}
                Effect::MailboxPop { mailbox, .. } => {
                    // A pop takes a message the unit already read and
                    // never parks: an empty mailbox stalls instead.
                    fp.mailbox_receives.push(*mailbox);
                }
                Effect::DmaEnqueue { request, payload } => {
                    fp.dma_writes.extend(request.main_storage_write());
                    fp.dma_reads
                        .extend(request.main_storage_read(payload.is_some()));
                    fp.dma_local_stores.extend(
                        request
                            .local_store_range()
                            .map(|range| (request.issuer(), range)),
                    );
                }
                Effect::WaitOnEvent { target, source } => {
                    fp.wait_units.push(*source);
                    match target {
                        cellgov_effects::WaitTarget::Mailbox(id) => fp.wait_mailboxes.push(*id),
                        cellgov_effects::WaitTarget::Signal(id) => fp.wait_signals.push(*id),
                        cellgov_effects::WaitTarget::Barrier(id) => fp.wait_barriers.push(*id),
                    }
                }
                Effect::WakeUnit { target, .. } => {
                    fp.wake_targets.push(*target);
                }
                Effect::SignalUpdate { signal, .. } => {
                    fp.signal_updates.push(*signal);
                }
                Effect::SpuSignalWrite { target, .. } => {
                    fp.signal_writes.push(*target);
                }
                Effect::SpuLocalStoreWrite {
                    target, lsa, bytes, ..
                } => {
                    fp.local_store_accesses.extend(
                        ByteRange::new(GuestAddr::new(u64::from(*lsa)), bytes.len() as u64)
                            .map(|range| (*target, range)),
                    );
                }
                Effect::SpuLocalStoreRead {
                    target, lsa, len, ..
                } => {
                    fp.local_store_accesses.extend(
                        ByteRange::new(GuestAddr::new(u64::from(*lsa)), u64::from(*len))
                            .map(|range| (*target, range)),
                    );
                }
                Effect::ReservationAcquire { line_addr, .. } => {
                    fp.reservation_lines
                        .push(*line_addr & !(RESERVATION_LINE_BYTES - 1));
                }
                Effect::ConditionalStore { range, .. } => {
                    fp.shared_writes.push(*range);
                }
                Effect::FaultRaised { .. }
                | Effect::TraceMarker { .. }
                | Effect::RsxLabelWrite { .. }
                | Effect::RsxReportTimerWrite { .. }
                | Effect::RsxFlipRequest { .. }
                | Effect::RsxDriverQueueFlags { .. } => {}
            }
        }
        fp
    }

    /// True when swapping these two steps could change the observable
    /// outcome [FlanaganGodefroid2005 p:3 s:2.2 Definition 1].
    ///
    /// The two steps must belong to different units. The reservation
    /// and DMA clauses read only the cross-unit half of the hardware
    /// rule, so a same-unit pair gets an answer the hardware does not
    /// give. Program order already holds a unit's own steps apart.
    ///
    /// Returns `true` unless it can prove the pair independent.
    /// O(n*m) over each category's populated vectors, and a step
    /// usually populates one or two.
    pub fn conflicts(&self, other: &StepFootprint) -> bool {
        self.memory_conflict(other)
            || self.mailbox_conflict(other)
            || self.signal_conflict(other)
            || self.local_store_conflict(other)
            || self.reservation_conflict(other)
            || self.timing_conflict(other)
    }

    /// Bernstein's conditions over main storage, for accesses now and
    /// for transfers at completion.
    ///
    /// A guest load of committed memory emits `SharedReadIntent`, so a
    /// write-read race conflicts even when the read steers a later store
    /// to a disjoint address. A PPU block's instruction fetch from the
    /// text region is a read too, so a fetch conflicts with another
    /// unit's write there. Two loads of the same bytes stay independent.
    #[inline]
    fn memory_conflict(&self, other: &StepFootprint) -> bool {
        // Bernstein's three intersections; two reads are the one pairing
        // left out.
        ranges_overlap(&self.shared_writes, &other.shared_writes)
            || ranges_overlap(&self.shared_reads, &other.shared_writes)
            || ranges_overlap(&other.shared_reads, &self.shared_writes)
            // Bernstein again, over what a transfer does at completion
            // against what the other step does now. Two reads are the
            // one pairing left out, here as above.
            || ranges_overlap(&self.shared_writes, &other.dma_writes)
            || ranges_overlap(&other.shared_writes, &self.dma_writes)
            || ranges_overlap(&self.shared_writes, &other.dma_reads)
            || ranges_overlap(&other.shared_writes, &self.dma_reads)
            || ranges_overlap(&self.shared_reads, &other.dma_writes)
            || ranges_overlap(&other.shared_reads, &self.dma_writes)
            || ranges_overlap(&self.dma_writes, &other.dma_writes)
            || ranges_overlap(&self.dma_writes, &other.dma_reads)
            || ranges_overlap(&other.dma_writes, &self.dma_reads)
    }

    #[inline]
    fn mailbox_conflict(&self, other: &StepFootprint) -> bool {
        ids_overlap(&self.mailbox_sends, &other.mailbox_receives)
            || ids_overlap(&other.mailbox_sends, &self.mailbox_receives)
            || ids_overlap(&self.mailbox_sends, &other.mailbox_sends)
            // A send or a receive moves the occupancy a count read
            // reports.
            || ids_overlap(&self.mailbox_counts, &other.mailbox_sends)
            || ids_overlap(&other.mailbox_counts, &self.mailbox_sends)
            || ids_overlap(&self.mailbox_counts, &other.mailbox_receives)
            || ids_overlap(&other.mailbox_counts, &self.mailbox_receives)
            // Two receive attempts on one mailbox are order-dependent
            // with no step sending: the pipeline pops the FIFO for
            // whichever commits first and blocks the other, so the swap
            // decides which unit takes the message.
            || ids_overlap(&self.mailbox_receives, &other.mailbox_receives)
    }

    /// Signals, wakes, signal-register writes and barrier waits.
    #[inline]
    fn signal_conflict(&self, other: &StepFootprint) -> bool {
        ids_overlap(&self.signal_updates, &other.signal_updates)
            || ids_overlap(&self.signal_updates, &other.wait_signals)
            || ids_overlap(&other.signal_updates, &self.wait_signals)
            // A wake enables only the unit it names: `WaitOnEvent`
            // blocks its source and reads no target, and the one path
            // back to runnable is a `WakeUnit` naming that unit.
            || ids_overlap(&self.wake_targets, &other.wait_units)
            || ids_overlap(&other.wake_targets, &self.wait_units)
            // A signal write reaches every step of its target, whose
            // reads of the register emit nothing.
            || ids_overlap(&self.signal_writes, &other.signal_writes)
            || other
                .local_store_owner
                .is_some_and(|unit| self.signal_writes.contains(&unit))
            || self
                .local_store_owner
                .is_some_and(|unit| other.signal_writes.contains(&unit))
            // A false dependency: no registry holds barrier state, so a
            // barrier wait's one consequence is its own unit's status.
            || ids_overlap(&self.wait_barriers, &other.wait_barriers)
    }

    /// Another processor's access to a local store reaches every step
    /// of its owner, whose loads and stores emit nothing, and any other
    /// access to the same bytes.
    ///
    /// A transfer's end in that local store is the issuer's own, so the
    /// owner clause covers a transfer queued there, and the in-flight
    /// clauses one landing.
    #[inline]
    fn local_store_conflict(&self, other: &StepFootprint) -> bool {
        let reaches_owner = |access: &StepFootprint, stepper: &StepFootprint| {
            stepper.local_store_owner.is_some_and(|unit| {
                access
                    .local_store_accesses
                    .iter()
                    .any(|(owner, _)| *owner == unit)
            })
        };
        reaches_owner(self, other)
            || reaches_owner(other, self)
            || local_stores_overlap(&self.local_store_accesses, &other.local_store_accesses)
    }

    #[inline]
    fn reservation_conflict(&self, other: &StepFootprint) -> bool {
        // A write before the step clears the entry the step checks as
        // it begins, and a write after it clears the entry in a later
        // step. Two holders of one line do not conflict for holding it.
        let clears_held = |writer: &StepFootprint, holder: &StepFootprint| {
            write_covers_any_line(&writer.shared_writes, &holder.held_reservation_lines)
                || write_covers_any_line(&writer.dma_writes, &holder.held_reservation_lines)
        };
        // No read-against-reservation clause: what loses a reservation
        // is a store or another modification of the granule, or an act
        // of the holder itself [PPC-Book2 p:10 s:1.7.3.1]. Another
        // unit's load leaves the entry, and the verdict of its later
        // conditional store, alone.
        write_covers_any_line(&self.shared_writes, &other.reservation_lines)
            || write_covers_any_line(&other.shared_writes, &self.reservation_lines)
            // A landing clears every other unit's reservation whose line
            // its destination touches, even where the bytes miss the
            // store's own range (`Runtime::host_write` sweeps the
            // write's range and exempts the issuer alone). A source read
            // clears nothing.
            || write_covers_any_line(&self.dma_writes, &other.reservation_lines)
            || write_covers_any_line(&other.dma_writes, &self.reservation_lines)
            || lines_overlap(&self.reservation_lines, &other.reservation_lines)
            || clears_held(self, other)
            || clears_held(other, self)
    }

    /// Where ticks decide the outcome: in-flight landings, clock reads,
    /// and the PPE's thread scheduling.
    #[inline]
    fn timing_conflict(&self, other: &StepFootprint) -> bool {
        // A PPE step's ticks read how many other PPE threads were
        // runnable, which a step that parks, wakes, creates or finishes
        // one of them decides.
        let sibling_moved = |reader: &StepFootprint, changer: &StepFootprint| {
            reader
                .ppe_sibling_reader
                .is_some_and(|r| changer.ppe_status_changes.iter().any(|&u| u != r))
        };
        // A PPE thread's steps read the issue pressure of its siblings.
        let pressure_moved = |reader: &StepFootprint, changer: &StepFootprint| {
            reader
                .ppe_sibling_reader
                .zip(changer.ppe_pressure_changer)
                .is_some_and(|(r, c)| r != c)
        };
        // One step's cost decides where an in-flight transfer lands,
        // and the other step reads or writes the bytes it lands on.
        touches_inflight(self, other)
            || touches_inflight(other, self)
            // Every step carries ticks, so every step decides which side
            // of a landing the step that rides it falls on.
            || self.rides_a_landing()
            || other.rides_a_landing()
            // A wake's tick can decide the value a clock reader saw (see
            // `reads_clock`), and it can store that value anywhere.
            || self.reads_clock
            || other.reads_clock
            || sibling_moved(self, other)
            || sibling_moved(other, self)
            || pressure_moved(self, other)
            || pressure_moved(other, self)
            // The order PPE threads become runnable in decides which of
            // them hold the PPE's two hardware threads.
            || (!self.ppe_status_changes.is_empty() && !other.ppe_status_changes.is_empty())
    }

    /// True when the step accessed no shared resources.
    ///
    /// A step this returns `true` for can still conflict: one that
    /// rides a landing conflicts with every step.
    pub fn is_local_only(&self) -> bool {
        self.shared_writes.is_empty()
            && self.shared_reads.is_empty()
            && self.mailbox_sends.is_empty()
            && self.mailbox_receives.is_empty()
            && self.mailbox_counts.is_empty()
            && self.dma_writes.is_empty()
            && self.dma_reads.is_empty()
            && self.signal_updates.is_empty()
            && self.wait_mailboxes.is_empty()
            && self.wait_signals.is_empty()
            && self.wait_barriers.is_empty()
            && self.wait_units.is_empty()
            && self.wake_targets.is_empty()
            && self.signal_writes.is_empty()
            && self.local_store_accesses.is_empty()
            && self.reservation_lines.is_empty()
            && self.held_reservation_lines.is_empty()
            && self.inflight_dma_ranges.is_empty()
            && self.dma_local_stores.is_empty()
            && self.inflight_local_stores.is_empty()
            && !self.reads_clock
            && self.ppe_sibling_reader.is_none()
            && self.ppe_status_changes.is_empty()
            && self.ppe_pressure_changer.is_none()
    }

    /// True when this step touches the bytes of a transfer that was in
    /// flight while it ran.
    ///
    /// Every step carries ticks, so any other step's position decides
    /// what this one sees, whether or not that step is in the flight.
    fn rides_a_landing(&self) -> bool {
        // `note_inflight` reads the queue after the commit that filed
        // the request, so an enqueue's destination always sits in its
        // own in-flight set. The step's own DMA ranges stay out of the
        // pairing for that reason.
        ranges_overlap(&self.inflight_dma_ranges, &self.shared_writes)
            || ranges_overlap(&self.inflight_dma_ranges, &self.shared_reads)
            || write_covers_any_line(&self.inflight_dma_ranges, &self.reservation_lines)
            || write_covers_any_line(&self.inflight_dma_ranges, &self.held_reservation_lines)
            || local_stores_overlap(&self.inflight_local_stores, &self.local_store_accesses)
            || owns_inflight_local_store(self, self)
    }
}

/// True when a transfer was in flight during `during`'s step, and
/// `accessor`'s step touched the bytes that transfer moves.
///
/// The last clause reads a landing as the write it is, the way the
/// reservation clause of [`StepFootprint::conflicts`] does. It
/// over-approximates: the in-flight set holds a source beside its
/// destination, and a source read sweeps nothing.
fn touches_inflight(during: &StepFootprint, accessor: &StepFootprint) -> bool {
    ranges_overlap(&during.inflight_dma_ranges, &accessor.shared_writes)
        || ranges_overlap(&during.inflight_dma_ranges, &accessor.shared_reads)
        || ranges_overlap(&during.inflight_dma_ranges, &accessor.dma_writes)
        || ranges_overlap(&during.inflight_dma_ranges, &accessor.dma_reads)
        || write_covers_any_line(&during.inflight_dma_ranges, &accessor.reservation_lines)
        || write_covers_any_line(
            &during.inflight_dma_ranges,
            &accessor.held_reservation_lines,
        )
        || local_stores_overlap(&during.inflight_local_stores, &accessor.dma_local_stores)
        || local_stores_overlap(
            &during.inflight_local_stores,
            &accessor.local_store_accesses,
        )
        || owns_inflight_local_store(during, accessor)
}

/// True when a transfer in flight during `during`'s step reads or writes
/// the local store of the unit that took `accessor`'s step.
fn owns_inflight_local_store(during: &StepFootprint, accessor: &StepFootprint) -> bool {
    accessor.local_store_owner.is_some_and(|unit| {
        during
            .inflight_local_stores
            .iter()
            .any(|(owner, _)| *owner == unit)
    })
}

/// True when a range in `a` and a range in `b` are bytes of one unit's
/// local store.
fn local_stores_overlap(
    a: &[(cellgov_event::UnitId, ByteRange)],
    b: &[(cellgov_event::UnitId, ByteRange)],
) -> bool {
    a.iter()
        .any(|(ua, ra)| b.iter().any(|(ub, rb)| ua == ub && ra.overlaps(*rb)))
}

fn ranges_overlap(a: &[ByteRange], b: &[ByteRange]) -> bool {
    for ra in a {
        for rb in b {
            if ra.overlaps(*rb) {
                return true;
            }
        }
    }
    false
}

fn ids_overlap<T: PartialEq>(a: &[T], b: &[T]) -> bool {
    for x in a {
        for y in b {
            if x == y {
                return true;
            }
        }
    }
    false
}

/// Whether any of `writes` touches a byte of any 128-byte line in
/// `lines`.
///
/// Neither `saturating_add` can saturate, so neither folds a wrapped
/// range onto the top of the address space:
///
/// - `ByteRange::new` refuses a range whose exclusive end overflows,
///   and `ByteRange::contiguous_u32` cannot build one, so
///   `w_start + (w_len - 1)` stays below `u64::MAX`.
/// - `from_effects` masks every line address to a multiple of the
///   granule, so `line_addr + 127` reaches `u64::MAX` at the top line
///   and no further. The loop debug-asserts that mask.
fn write_covers_any_line(writes: &[ByteRange], lines: &[u64]) -> bool {
    for w in writes {
        let w_start = w.start().raw();
        let w_len = w.length();
        if w_len == 0 {
            continue;
        }
        let w_end = w_start.saturating_add(w_len - 1);
        for &line_addr in lines {
            // `from_effects` masks every line it pushes, and
            // `reservation_lines` is public, so a caller can push an
            // unmasked address.
            debug_assert_eq!(
                line_addr & (RESERVATION_LINE_BYTES - 1),
                0,
                "reservation line {line_addr:#x} is not granule-aligned",
            );
            let line_end = line_addr.saturating_add(RESERVATION_LINE_BYTES - 1);
            if w_start <= line_end && line_addr <= w_end {
                return true;
            }
        }
    }
    false
}

fn lines_overlap(a: &[u64], b: &[u64]) -> bool {
    for x in a {
        for y in b {
            if x == y {
                return true;
            }
        }
    }
    false
}

#[cfg(test)]
#[path = "tests/dependency_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/ppe_sibling_tests.rs"]
mod ppe_sibling_tests;

#[cfg(test)]
#[path = "tests/ppe_pressure_tests.rs"]
mod ppe_pressure_tests;
