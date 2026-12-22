//! Conservative dependency analysis for schedule exploration.
//!
//! [`StepFootprint`] holds the shared resources one step touched, and
//! [`StepFootprint::conflicts`] answers whether a swap of two steps
//! could change what either observes. The answer over-approximates
//! [FlanaganGodefroid2005 p:3 s:2.2]: a false dependency costs
//! exploration budget alone. The search stops at a discarded batch.
//!
//! The footprint has gaps that can hide a dependency:
//!
//! - Timer wakes can change PPE sibling counts. Expiring waits' memory writes still
//!   reach [`StepFootprint::note_host_writes`].
//! - The RSX FIFO cursor, call stack and flip state are absent. The footprint still
//!   records the advance pass's memory writes.
//! - The footprint omits a DMA completion's wake of its issuer. The park it ends still
//!   reaches [`StepFootprint::wait_units`].
//! - LV2 sync and timer parks can lack a record of either the park or its release.
//!   Staged child initialization stops the search.
//! - A group terminate or exit can finish other units without a footprint entry.
//! - Raw SPU `sys_raw_spu_set_int_stat` and `sys_raw_spu_set_spu_cfg` can change state
//!   without a footprint entry.

use cellgov_effects::Effect;
use cellgov_exec::YieldReason;
use cellgov_mem::{ByteRange, GuestAddr};
use cellgov_sync::{BarrierId, MailboxId, SignalId, RESERVATION_LINE_BYTES};

/// The runtime reported observations for a different step.
///
/// A call before commit or after a restore can still match the index. See
/// [`StepFootprint::note_commit`] for the required order.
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
/// Use [`StepFootprint::from_step`] if the step result carries a park.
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
    /// Reservation line the unit checked when it entered the step.
    ///
    /// A cross-unit write can clear the line and raise the SPU reservation lost event.
    /// The check emits no effect.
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
    /// Unit whose local store the step's own loads and stores can access.
    ///
    /// The loads and stores emit no effects, so the dependency check treats the step
    /// as touching the entire local store.
    pub local_store_owner: Option<cellgov_event::UnitId>,
    /// Whether a step sampled guest time or used it to produce a result.
    ///
    /// A wake can set the reader's clock to the waker's tick. A clock reader therefore
    /// conflicts with every step.
    pub reads_clock: bool,
    /// PPE thread whose step depends on its runnable siblings.
    ///
    /// A runnable sibling changes issue timing and limits the batch to the next grid
    /// line on the thread's own clock.
    pub ppe_sibling_reader: Option<cellgov_event::UnitId>,
    /// PPE threads whose runnable status changed between selection and commit.
    pub ppe_status_changes: Vec<cellgov_event::UnitId>,
    /// PPE thread whose step changed the issue pressure that its siblings read.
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

    /// Add observations from the step's commit.
    ///
    /// Call directly after `commit_step`. Pass the selection's runnable set, which a
    /// recycling commit can empty from `RuntimeStep::runnable`.
    ///
    /// This method expands aliases before it adds host writes. Each host write
    /// expands through the address space where it landed.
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

    /// Compare PPE runnable status across a commit before the next step can wake other
    /// units.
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

    /// Widen the recorded ranges to include their sibling views.
    ///
    /// Call before adding host writes, which already expand through their own address
    /// spaces.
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
    /// Call after commit to include transfers that landed during the commit. Transfers
    /// that land at step entry or during a warp precede the selected step.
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
            let request = completion.request();
            self.inflight_dma_ranges
                .extend(request.main_storage_write());
            self.inflight_dma_ranges
                .extend(request.main_storage_read(payloaded));
        }
    }

    /// Record the effects of the LV2 dispatch after commit.
    ///
    /// Record a mailbox send as a wake too. The send can release a park that the
    /// mailbox dependency check cannot see.
    pub fn note_lv2_effects(&mut self, rt: &cellgov_core::Runtime) {
        let lv2_effects = &rt.observations().lv2_effects;
        self.merge(Self::from_effects(lv2_effects));
        for effect in lv2_effects {
            if let Effect::MailboxSend { mailbox, .. } = effect {
                // Recording the wake regardless of the target's state can only add
                // dependencies.
                self.wake_targets
                    .push(cellgov_event::UnitId::new(mailbox.raw()));
            }
        }
    }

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

    /// Record host writes after commit, including writes at step entry and during the
    /// warp.
    ///
    /// Each write expands through its own address space. DMA landings belong to
    /// [`StepFootprint::note_inflight`].
    pub fn note_host_writes(&mut self, rt: &cellgov_core::Runtime) {
        for write in &rt.observations().host_writes {
            let record = |fp: &mut Self, write: &cellgov_core::HostWrite| {
                fp.shared_writes.push(write.range);
                fp.shared_writes
                    .extend(rt.shared_alias_ranges_in(write.space, write.range));
            };
            match write.writer {
                // LV2, hypercall and RSX report writes may store a value derived from
                // the guest clock.
                cellgov_trace::HostWriter::Lv2Effect
                | cellgov_trace::HostWriter::SyscallOutParam
                | cellgov_trace::HostWriter::WakeContinuation
                | cellgov_trace::HostWriter::Hypervisor
                | cellgov_trace::HostWriter::RsxReportTimer => {
                    record(self, write);
                    self.reads_clock = true;
                }
                // The FIFO advance pass has no step of its own. The commit that lands
                // its writes determines when a poller can see them.
                cellgov_trace::HostWriter::SharedViewSeed
                | cellgov_trace::HostWriter::RsxMirror
                | cellgov_trace::HostWriter::SpuProblemState => {
                    record(self, write);
                }
                cellgov_trace::HostWriter::DmaCompletion => {}
                // `expand_aliases` widens the step's own and in-flight ranges to the
                // sibling views, and `record` widens a host write. So the footprint
                // already covers a fanout's target range.
                cellgov_trace::HostWriter::SharedViewFanout => {}
                cellgov_trace::HostWriter::Placement => {}
            }
        }
    }

    /// Extract a footprint from the effects emitted in one step.
    ///
    /// Use [`StepFootprint::from_step`] to include a park. RSX host writes reach
    /// [`StepFootprint::note_host_writes`], but flip state has no footprint.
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
    /// Compare steps from distinct units. Program order already constrains steps from
    /// one unit.
    ///
    /// The test is conservative and costs O(n*m) over each populated pair of range
    /// vectors.
    pub fn conflicts(&self, other: &StepFootprint) -> bool {
        self.memory_conflict(other)
            || self.mailbox_conflict(other)
            || self.signal_conflict(other)
            || self.local_store_conflict(other)
            || self.reservation_conflict(other)
            || self.timing_conflict(other)
    }

    /// Test overlapping main-storage accesses, including instruction fetches and DMA
    /// completions.
    #[inline]
    fn memory_conflict(&self, other: &StepFootprint) -> bool {
        ranges_overlap(&self.shared_writes, &other.shared_writes)
            || ranges_overlap(&self.shared_reads, &other.shared_writes)
            || ranges_overlap(&other.shared_reads, &self.shared_writes)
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

    /// Test overlaps with an SPU owner's unrecorded accesses and with other explicit
    /// local-store accesses.
    ///
    /// A queued transfer uses its issuer's local store. The in-flight check covers the
    /// transfer's completion.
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
            // A DMA write clears other units' reservations on every line it touches,
            // even if the transfer misses the bytes of a store.
            || write_covers_any_line(&self.dma_writes, &other.reservation_lines)
            || write_covers_any_line(&other.dma_writes, &self.reservation_lines)
            || lines_overlap(&self.reservation_lines, &other.reservation_lines)
            || clears_held(self, other)
            || clears_held(other, self)
    }

    #[inline]
    fn timing_conflict(&self, other: &StepFootprint) -> bool {
        let sibling_moved = |reader: &StepFootprint, changer: &StepFootprint| {
            reader
                .ppe_sibling_reader
                .is_some_and(|r| changer.ppe_status_changes.iter().any(|&u| u != r))
        };
        let pressure_moved = |reader: &StepFootprint, changer: &StepFootprint| {
            reader
                .ppe_sibling_reader
                .zip(changer.ppe_pressure_changer)
                .is_some_and(|(r, c)| r != c)
        };
        touches_inflight(self, other)
            || touches_inflight(other, self)
            || self.rides_a_landing()
            || other.rides_a_landing()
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
        // Exclude enqueue ranges from the test because `note_inflight` reads the queue
        // after the enqueue.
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
/// The in-flight set merges transfer sources and destinations. Treat both as writes
/// for the reservation check.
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

/// Test writes against 128-byte reservation lines.
///
/// A `ByteRange` has a representable exclusive end. The highest aligned reservation
/// line ends at `u64::MAX`.
fn write_covers_any_line(writes: &[ByteRange], lines: &[u64]) -> bool {
    for w in writes {
        let w_start = w.start().raw();
        let w_len = w.length();
        if w_len == 0 {
            continue;
        }
        let w_end = w_start.saturating_add(w_len - 1);
        for &line_addr in lines {
            // Callers can supply unaligned addresses through the public
            // `reservation_lines` field.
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
