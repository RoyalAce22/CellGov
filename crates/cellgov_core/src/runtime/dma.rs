//! DMA completion handling. [`Runtime::fire_dma_completions`] runs per
//! commit, at step entry before the scheduler selects a unit, and in the
//! all-blocked time warp. It wakes issuers whose modeled-latency window
//! arrived.
//! [`Runtime::drain_pending_dma`] runs at the end of a scenario that no
//! run-stopping refusal stopped, and lands every outstanding transfer
//! that no suspended queue holds.
//! [`Runtime::land_issuer_dma`] runs at an SPU thread's exit and lands
//! that thread's outstanding transfers.

use std::borrow::Cow;

use cellgov_dma::{translation_fault, DmaCompletion, MfcCommandError, TransferReach};
use cellgov_exec::UnitStatus;
use cellgov_lv2::thread_group::ThreadGroupTable;
use cellgov_mem::{ByteRange, GuestMemory};
use cellgov_time::GuestTicks;
use cellgov_trace::HostWriter;

use super::host_write::{unsettled_target, HostWriteTarget, UnsettledHostWrite};
use super::spaces::{fanout_targets, AddressSpaceId, SpaceTable};
use super::spu_window::{window_target, WindowTarget};
use super::Runtime;

/// The fronts of one drain's refused puts, in queue order, as
/// [`cellgov_dma::DueCommands::fronts`] gives them.
type RefusedFronts =
    std::iter::Peekable<std::vec::IntoIter<(usize, DmaCompletion, Option<Vec<u8>>)>>;

/// The fault a transfer raises when the queue reaches it, or `None`.
///
/// A main-storage range faults when:
///
/// - it runs past the effective-address space (a data-segment fault);
/// - an MFC-unmapped span of space 0 holds a byte of it (a data-segment
///   fault);
/// - space 0 has no region for a byte of it. The fault is a data-storage
///   fault when the byte's effective segment holds a region byte that the
///   MFC translates, and a data-segment fault otherwise;
/// - space 0 has a region for it that the access may not use (a
///   data-storage fault).
///
/// CellGov models no segment table ([`translation_fault`]).
/// [CBEA p:120 s:9.1.7] a segment fault raises the MFC data-segment interrupt; a mapping fault or a protection violation raises the MFC data-storage interrupt.
/// Return the refusal the queue records for transfer `c` when it reaches it: an
/// SPU thread window's refusal for a transfer through one, else the
/// main-memory translation fault.
fn transfer_refusal(
    memory: &GuestMemory,
    groups: &ThreadGroupTable,
    c: &DmaCompletion,
    payloaded: bool,
) -> Option<MfcCommandError> {
    match window_target(groups, c) {
        Some(target) => target.err(),
        None => translation_fault(memory, c, payloaded),
    }
}

/// The stop that transfer `c` names when it reads a byte of main storage
/// that a device owns, or `None`.
///
/// The device writes such a byte with no guest instruction behind the
/// write, so the bytes that would land are not known. The stop names the
/// first byte of the source and the owner's register file.
fn owned_source(
    memory: &GuestMemory,
    groups: &ThreadGroupTable,
    c: &DmaCompletion,
    payloaded: bool,
) -> Option<UnsettledHostWrite> {
    if window_target(groups, c).is_some() {
        return None;
    }
    let source = c.request().main_storage_read(payloaded)?;
    let (byte, register_file) = memory.owned_in(source.start().raw(), source.length())?;
    Some(UnsettledHostWrite {
        writer: HostWriter::DmaCompletion,
        space: AddressSpaceId::BOOT,
        addr: source.start().raw(),
        register_file,
        owners: memory.owner_count(byte),
    })
}

/// The bytes that refused put `c` lands in front of the page that refused
/// it, or `None` when it lands none.
///
/// The refused byte is the first byte of the destination that one of
/// these holds:
///
/// - a read-only span of space 0;
/// - no region, as the data-storage fault names it.
///
/// The put lands the bytes in front of it when these hold:
///
/// - the queue refused it as a data-storage fault;
/// - the refused byte is a byte of its destination after the first;
/// - space 0 takes a write of every byte in front of that byte.
///
/// The `spu_mfc_put_crosses_rodata`, `spu_mfc_put_partial_rodata` and
/// `spu_mfc_put_crosses_unmapped` console captures show that the console
/// lands each byte in front of a read-only page or a page that nothing
/// maps, whole lines and parts of a line alike.
fn refused_front(
    memory: &GuestMemory,
    groups: &ThreadGroupTable,
    c: &DmaCompletion,
    error: MfcCommandError,
) -> Option<u64> {
    let MfcCommandError::DataStorage { ea: refused } = error else {
        return None;
    };
    if window_target(groups, c).is_some() {
        return None;
    }
    let destination = c.request().main_storage_write()?;
    let start = destination.start().raw();
    let unbacked = (refused > start).then_some(refused);
    let byte = match (memory.read_only_byte(start, destination.length()), unbacked) {
        (Some(read_only), Some(unbacked)) => read_only.min(unbacked),
        (read_only, unbacked) => read_only.or(unbacked)?,
    };
    let front = byte - start;
    if front == 0 {
        return None;
    }
    let span = ByteRange::new(destination.start(), front)?;
    memory
        .validate_write(span, front as usize)
        .is_ok()
        .then_some(front)
}

/// What a drain does with transfer `c`, which the queue reached.
///
/// - A transfer that reads a byte a device owns is held, and `held`
///   keeps the stop ([`owned_source`]).
/// - A transfer whose address does not translate gets a refusal. A
///   refused put lands its front first ([`refused_front`]).
/// - A main-storage landing that a register file cannot settle is held,
///   and `held` keeps the stop. The front of a refused put is such a
///   landing too.
/// - Any other transfer completes.
///
/// A held transfer stays queued: its tag group stays outstanding, and its
/// completion wakes nobody.
fn reach_transfer(
    memory: &GuestMemory,
    spaces: &SpaceTable,
    groups: &ThreadGroupTable,
    c: &DmaCompletion,
    payloaded: bool,
    held: &mut Option<UnsettledHostWrite>,
) -> TransferReach {
    if let Some(stop) = owned_source(memory, groups, c, payloaded) {
        held.get_or_insert(stop);
        return TransferReach::Hold;
    }
    if let Some(error) = transfer_refusal(memory, groups, c, payloaded) {
        let Some(front) = refused_front(memory, groups, c, error) else {
            return TransferReach::Refuse(error);
        };
        // The front lands as a completed put lands, so the register files
        // judge it, and its fanout, before any byte of it lands.
        let part = c
            .request()
            .front(front)
            .map(|request| DmaCompletion::new(request, c.completion_time()));
        let stop = part.and_then(|part| unsettled_landing(memory, spaces, groups, &part));
        if let Some(stop) = stop {
            held.get_or_insert(stop);
            return TransferReach::Hold;
        }
        return TransferReach::RefuseAfterFront { error, front };
    }
    match unsettled_landing(memory, spaces, groups, c) {
        Some(stop) => {
            held.get_or_insert(stop);
            TransferReach::Hold
        }
        None => TransferReach::Complete,
    }
}

/// What a drain probe does with transfer `c`: [`reach_transfer`] with the
/// held stop discarded. The probe lands nothing.
///
/// The refusal reads the region layout and the thread-group table, and a
/// completion changes neither. A transfer through the SPU thread window
/// therefore reaches its target thread here as it does in a drain.
pub(super) fn probe_reach(
    memory: &GuestMemory,
    spaces: &SpaceTable,
    groups: &ThreadGroupTable,
    c: &DmaCompletion,
    payloaded: bool,
) -> TransferReach {
    reach_transfer(memory, spaces, groups, c, payloaded, &mut None)
}

/// The stop that the main-storage landing of `c` names when a register
/// file cannot settle it, or `None`.
///
/// The landing is the put's destination in space 0 and each sibling view
/// that the fanout replicates it into. A get and a transfer through the
/// SPU thread window land in a local store, so no register file judges
/// them.
fn unsettled_landing(
    memory: &GuestMemory,
    spaces: &SpaceTable,
    groups: &ThreadGroupTable,
    c: &DmaCompletion,
) -> Option<UnsettledHostWrite> {
    if c.length() == 0
        || c.direction() == cellgov_dma::DmaDirection::Get
        || window_target(groups, c).is_some()
    {
        return None;
    }
    let destination = HostWriteTarget {
        writer: HostWriter::DmaCompletion,
        space: AddressSpaceId::BOOT,
        range: c.destination(),
    };
    let mut targets = vec![destination];
    targets.extend(
        fanout_targets(spaces, AddressSpaceId::BOOT, c.destination())
            .into_iter()
            .map(|(space, range)| HostWriteTarget {
                writer: HostWriter::SharedViewFanout,
                space,
                range,
            }),
    );
    unsettled_target(memory, spaces, &targets)
}

impl Runtime {
    /// Commit one DMA completion's payload to its destination.
    ///
    /// The regions and the register files always take the write. The
    /// queue hands over only a transfer that [`reach_transfer`] completed
    /// at this instant, and the runtime applies it before anything else
    /// touches memory.
    ///
    /// The write sweeps overlapping reservations, the issuer's included.
    /// DMA commits independently of `SharedWriteIntent`. Without the
    /// sweep, an MFC_PUT leaves a stale reservation, and a later
    /// `stwcx` / `putllc` reads it as still held.
    /// [PPC-Book2 p:10 s:1.7.3.1] the issuer's own reservation is
    /// preserved; only other processors' reservations are invalidated.
    /// That rule covers a PPU's own stores, not a DMA.
    /// [CBE-Handbook p:479 s:18.6.4] the atomic unit's snoop hardware resets a lock-line reservation when an outside entity modifies the line, and a local SPE action raises no lost event.
    /// The `spu_own_put_reservation` and `spu_own_put_timing` console
    /// captures: the issuer's own MFC put acts as an outside entity. It
    /// resets the issuer's reservation and raises the lost event when it
    /// lands, and a getllar taken between its issue and its landing is
    /// lost too.
    fn apply_dma_transfer(&mut self, c: &DmaCompletion, payload: Option<&[u8]>) {
        // A transfer of no bytes touches no address, so its ends need not
        // name a writable region and nothing lands.
        // [CBEA p:116 s:9.1.4 MFC Transfer Size or List Size Channel] Zero is a valid MFC transfer size.
        if c.length() == 0 {
            return;
        }
        let window = window_target(self.lv2_host.thread_groups(), c);
        if c.direction() == cellgov_dma::DmaDirection::Get {
            match window {
                Some(Ok(target)) => self.land_in_window(c, target, &[]),
                _ => self.land_get(c),
            }
            return;
        }
        let Some(bytes) = self.put_source(c, payload) else {
            return;
        };
        if let Some(Ok(target)) = window {
            self.land_in_window(c, target, &bytes);
            return;
        }
        // Both ends resolve in space 0 (see the `spaces` module docs);
        // the fanout below is the only part of a transfer that reaches
        // another space.
        let written = self.host_write(
            HostWriter::DmaCompletion,
            AddressSpaceId::BOOT,
            c.destination(),
            &bytes,
            None,
        );
        let why = "the queue translated the DMA destination and the register files settled it \
                   when it reached the transfer";
        let site = "runtime.dma_destination_refused";
        if self.landed_or_stopped(written, site, why).is_none() {
            return;
        }
        // A landing inside a shared view reaches the sibling views the
        // same way a committed store does. The bytes are the same bytes
        // whichever view names them, so a landing that replicated
        // nothing would leave the siblings holding what the transfer
        // replaced. The issuer is not exempt there either: every view of
        // the segment shares one reservation granule, so the sweep the
        // write already applies in space 0 is the sweep the aliases carry.
        //
        // A transfer can land over code a unit is executing: a title
        // that loads an overlay by MFC transfer is that shape. The
        // destination write and each alias write go through
        // `host_write`, which drops the predecoded code there.
        self.fanout_committed_range(AddressSpaceId::BOOT, c.destination(), None);
    }

    /// The bytes a completed put writes, read now: its inline payload, the
    /// issuer's local store, or main storage.
    ///
    /// `None` when the issuer has no local store to read.
    fn put_source<'a>(
        &mut self,
        c: &DmaCompletion,
        payload: Option<&'a [u8]>,
    ) -> Option<Cow<'a, [u8]>> {
        if let Some(data) = payload {
            return Some(Cow::Borrowed(data));
        }
        if !c.request().local_store_source() {
            let Some(bytes) = self.memory.read(c.source()) else {
                self.stop_at_unread_source(c);
                return None;
            };
            return Some(Cow::Owned(bytes.to_vec()));
        }
        // The source is a local-store offset, below 2^32.
        let (lsa, len) = (c.source().start().raw() as u32, c.length() as u32);
        let read = self
            .registry
            .unit(c.issuer())
            .and_then(|unit| unit.read_local_store(lsa, len));
        match read {
            Ok(bytes) => Some(Cow::Owned(bytes)),
            Err(err) => {
                self.lv2_host.log_invariant_break(
                    "runtime.dma_put_unread",
                    format_args!(
                        "{:?}: a completed MFC put of {len} bytes from local store 0x{lsa:08x} \
                         read no source ({err:?})",
                        c.issuer(),
                    ),
                );
                None
            }
        }
    }

    /// Land a completed transfer whose effective address is in the SPU
    /// thread window of its issuer's group.
    ///
    /// A put writes `bytes`, which its source held at completion, into
    /// the target's local store; a get reads the target's local store
    /// now. A put into a signal register or the inbound mailbox is that
    /// problem-state write, which wakes a target parked on it.
    ///
    /// [CBEA p:72 s:7.9.4] sndsig writes another SPU's signal-notification register through its effective address.
    fn land_in_window(&mut self, c: &DmaCompletion, target: WindowTarget, bytes: &[u8]) {
        let landed = match (c.direction(), target) {
            (cellgov_dma::DmaDirection::Get, WindowTarget::LocalStore { unit, lsa }) => {
                // The destination is a local-store offset, below 2^32.
                let into = c.destination().start().raw() as u32;
                let len = c.length() as u32;
                self.registry
                    .unit(unit)
                    .and_then(|source| source.read_local_store(lsa, len))
                    .and_then(|bytes| {
                        self.registry
                            .unit_mut(c.issuer())?
                            .land_local_store(into, &bytes)
                    })
            }
            (cellgov_dma::DmaDirection::Get, _) => Ok(()),
            (cellgov_dma::DmaDirection::Put, target) => {
                // A register put is 4 bytes.
                let word = || {
                    let mut value = [0; 4];
                    for (slot, byte) in value.iter_mut().zip(bytes) {
                        *slot = *byte;
                    }
                    u32::from_be_bytes(value)
                };
                match target {
                    WindowTarget::LocalStore { unit, lsa } => self
                        .registry
                        .unit_mut(unit)
                        .and_then(|unit| unit.land_local_store(lsa, bytes)),
                    WindowTarget::Signal { unit, register } => {
                        self.write_unit_signal(unit, register, word())
                    }
                    WindowTarget::InboundMailbox { unit } => self.write_unit_in_mbox(unit, word()),
                }
            }
        };
        if let Err(err) = landed {
            self.lv2_host.log_invariant_break(
                "runtime.dma_window_unlanded",
                format_args!(
                    "{:?}: a completed MFC transfer of {} bytes into the SPU thread window \
                     did not land ({err:?})",
                    c.issuer(),
                    c.length(),
                ),
            );
        }
    }

    /// Stop the run at completed transfer `c`, whose main-storage source the
    /// memory refuses to read. Nothing of `c` lands.
    ///
    /// The queue checked the source when it reached the transfer. A device
    /// can own a byte of it since then, and the run then keeps the stop
    /// ([`UnsettledHostWrite`]). Any other refusal is an invariant break,
    /// which the runtime logs.
    fn stop_at_unread_source(&mut self, c: &DmaCompletion) {
        let source = c.source();
        match self.memory.owned_in(source.start().raw(), source.length()) {
            Some((byte, register_file)) => {
                let owners = self.memory.owner_count(byte);
                self.unsettled_host_write.get_or_insert(UnsettledHostWrite {
                    writer: HostWriter::DmaCompletion,
                    space: AddressSpaceId::BOOT,
                    addr: source.start().raw(),
                    register_file,
                    owners,
                });
            }
            None => self.lv2_host.log_invariant_break(
                "runtime.dma_source_unread",
                format_args!(
                    "{:?}: the main-storage source at 0x{:x} of a completed MFC transfer that \
                     the queue checked does not read; nothing lands",
                    c.issuer(),
                    source.start().raw(),
                ),
            ),
        }
    }

    /// Land a completed get: read its source now and write the bytes
    /// into the issuer's local store.
    ///
    /// The source is read at completion, so a store another unit
    /// committed while the get was in flight is what lands.
    fn land_get(&mut self, c: &DmaCompletion) {
        let bytes = if c.length() == 0 {
            Vec::new()
        } else {
            let Some(bytes) = self.memory.read(c.source()) else {
                self.stop_at_unread_source(c);
                return;
            };
            bytes.to_vec()
        };
        // The destination is a local-store offset, below 2^32.
        let lsa = c.destination().start().raw() as u32;
        let landed = self
            .registry
            .unit_mut(c.issuer())
            .and_then(|unit| unit.land_local_store(lsa, &bytes));
        if let Err(err) = landed {
            self.lv2_host.log_invariant_break(
                "runtime.dma_get_unlanded",
                format_args!(
                    "{:?}: a completed MFC get of {} bytes to local store 0x{lsa:08x} did not \
                     land ({err:?}); the issuer checked the range at issue",
                    c.issuer(),
                    c.length(),
                ),
            );
        }
    }

    /// Apply the DMA completions due now and record each refused command
    /// the queue reaches; returns the fired completions for the trace.
    pub(super) fn fire_dma_completions(&mut self) -> Vec<(DmaCompletion, Option<Vec<u8>>)> {
        let processed = self.drain_dma_queue(self.time, None);
        self.land_processed_dma(processed)
    }

    /// Drain the queue through [`reach_transfer`]: every command due by
    /// `now`, or with `only`, every command of that issuer.
    ///
    /// A held transfer ends the drain, and the runtime keeps its stop
    /// ([`UnsettledHostWrite`]).
    fn drain_dma_queue(
        &mut self,
        now: GuestTicks,
        only: Option<cellgov_event::UnitId>,
    ) -> cellgov_dma::DueCommands {
        let (memory, spaces, groups) = (&self.memory, &self.spaces, self.lv2_host.thread_groups());
        let mut held = None;
        let reach = |c: &DmaCompletion, payloaded: bool| {
            reach_transfer(memory, spaces, groups, c, payloaded, &mut held)
        };
        let processed = match only {
            None => self.dma_queue.process_due_reaching(now, reach),
            Some(issuer) => self.dma_queue.process_issuer_reaching(issuer, reach),
        };
        if let Some(stop) = held {
            self.unsettled_host_write.get_or_insert(stop);
        }
        processed
    }

    /// Land every transfer `unit` still has queued, whatever its modeled
    /// time, and record each refused command the queue reaches; returns
    /// the landed completions for the trace.
    ///
    /// An SPU thread's exit or group exit runs this before LV2 settles
    /// the exit, so the transfers the thread queued have landed when its
    /// group's join returns. In the `spu_dma_after_exit` and
    /// `spu_dma_after_group_exit` captures, sixteen 16 KB puts queued just
    /// before `sys_spu_thread_exit` or `sys_spu_thread_group_exit` have
    /// all landed when the join returns.
    pub(super) fn land_issuer_dma(
        &mut self,
        unit: cellgov_event::UnitId,
    ) -> Vec<(DmaCompletion, Option<Vec<u8>>)> {
        // A held list the landings release queues more transfers, which
        // land in the next pass. The loop ends on the first pass that
        // reaches no command: every other pass removes at least one, and
        // a list queues finitely many.
        let mut landed = Vec::new();
        loop {
            let processed = self.drain_dma_queue(GuestTicks::new(u64::MAX), Some(unit));
            let reached = processed.completions.len() + processed.raised.len();
            landed.extend(self.land_processed_dma(processed));
            if reached == 0 {
                return landed;
            }
        }
    }

    /// Land each front of a refused put in `fronts` that the queue reached
    /// before its `completed`-th completion, so that the bytes land in
    /// queue order. A front wakes nobody: its command does not complete.
    fn land_refused_fronts(&mut self, fronts: &mut RefusedFronts, completed: usize) {
        while let Some((_, c, payload)) = fronts.next_if(|(ahead, ..)| *ahead <= completed) {
            self.apply_dma_transfer(&c, payload.as_deref());
        }
    }

    fn land_processed_dma(
        &mut self,
        processed: cellgov_dma::DueCommands,
    ) -> Vec<(DmaCompletion, Option<Vec<u8>>)> {
        for raised in processed.raised {
            self.raise_mfc_exception(raised);
        }
        let due = processed.completions;
        let mut fronts = processed.fronts.into_iter().peekable();
        for (i, (c, payload)) in due.iter().enumerate() {
            self.land_refused_fronts(&mut fronts, i);
            self.apply_dma_transfer(c, payload.as_deref());
            // A transfer through the SPU thread window is one the target's
            // multisource synchronization tracks, so its completion ends
            // that park as the issuer's own transfers do.
            for (owner, _) in self.dma_local_store_ends(c) {
                if owner != c.issuer() {
                    self.wake_if_stall_ends(owner, cellgov_exec::StallWake::MultisourceSync, false);
                }
            }
            // The transfer still commits, so the terminal memory
            // snapshot holds the payload. The `Runnable` override below
            // would replace either of these issuer states:
            // - `Finished`: process-exit residue (see the module doc in
            //   runtime/mod.rs), or an SPU that stopped before its
            //   transfer completed. An MFC put does not block the
            //   issuer.
            // - `Faulted`: the commit pipeline's `pre_validate` refused
            //   a later DmaEnqueue from the issuer, and that mark keeps
            //   the unit off the scheduler.
            // The transfer leaves the queue either way, so an SPU that
            // restarts sees its tag group complete. The MFC finishes the
            // transfers a stopped SPU queued: in the `spu_dma_after_stop`
            // capture, four 16 KB puts queued just before a stop all land
            // and their tag group completes.
            // [CBEA p:92 s:8.5.1] a stop request stops the SPU's instruction issue; the page says nothing of the MFC.
            if self.completion_wakes_issuer(c) {
                self.registry
                    .set_status_override(c.issuer(), UnitStatus::Runnable);
            }
        }
        self.land_refused_fronts(&mut fronts, usize::MAX);
        self.start_held_lists(due.iter().map(|(c, _)| c.issuer()));
        due
    }

    /// Whether completion `c` wakes its issuer. A Finished or Faulted
    /// issuer stays as it is. A unit stalled on another channel stays
    /// parked: only that channel's producer gives it a count. A unit
    /// stalled for a queue slot stays parked through a completion that
    /// frees none, such as a bus request before a put's last.
    fn completion_wakes_issuer(&self, c: &DmaCompletion) -> bool {
        if matches!(
            self.registry.effective_status(c.issuer()),
            Some(UnitStatus::Finished | UnitStatus::Faulted)
        ) {
            return false;
        }
        !self
            .registry
            .get(c.issuer())
            .and_then(|unit| unit.channel_stall())
            .is_some_and(|stall| {
                !stall.wake.ends_on_dma_completion()
                    || (stall.wake == cellgov_exec::StallWake::CommandQueueSlot
                        && !c.request().holds_slot())
            })
    }

    /// Start the lists that no queued command holds any more, and queue their commands.
    ///
    /// Returns whether a list queued a command. A list behind a fence or
    /// barrier reads its elements when the commands ahead of it complete.
    /// The runtime starts it here, between the issuer's steps, whatever
    /// the issuer's state.
    /// [CBEA p:69 s:7.9] a barrier orders the command and every later command of its tag group after the preceding commands of the group.
    fn start_held_lists(
        &mut self,
        issuers: impl IntoIterator<Item = cellgov_event::UnitId>,
    ) -> bool {
        let issuers: std::collections::BTreeSet<_> = issuers.into_iter().collect();
        let mut queued = false;
        for issuer in issuers {
            let view = cellgov_exec::MfcOrderingView::of_issuer(&self.dma_queue, issuer);
            let Some(unit) = self.registry.get_mut(issuer) else {
                continue;
            };
            for effect in unit.start_held_lists(view) {
                match effect {
                    cellgov_effects::Effect::DmaEnqueue { request, payload } => {
                        crate::commit::queue_transfer(
                            &mut self.dma_queue,
                            self.dma_latency.as_ref(),
                            self.time,
                            &request,
                            payload,
                        );
                    }
                    cellgov_effects::Effect::MfcInvalidCommand { issuer, command } => {
                        crate::commit::queue_refused(
                            &mut self.dma_queue,
                            self.dma_latency.as_ref(),
                            self.time,
                            issuer,
                            command,
                        );
                    }
                    other => {
                        self.lv2_host.log_invariant_break(
                            "runtime.held_list_effect",
                            format_args!(
                                "{issuer:?}: a held list started with an effect that is not an \
                                 MFC command ({other:?})"
                            ),
                        );
                        continue;
                    }
                }
                queued = true;
            }
        }
        queued
    }

    /// Each local-store range `c` reads or writes when it completes, with
    /// the unit that owns it: the issuer's end, and the target's end of
    /// a transfer through the SPU thread window.
    pub fn dma_local_store_ends(
        &self,
        c: &DmaCompletion,
    ) -> Vec<(cellgov_event::UnitId, ByteRange)> {
        let own = c
            .request()
            .local_store_range()
            .map(|range| (c.issuer(), range));
        let window = match window_target(self.lv2_host.thread_groups(), c) {
            Some(Ok(WindowTarget::LocalStore { unit, lsa })) => {
                ByteRange::new(cellgov_mem::GuestAddr::new(u64::from(lsa)), c.length())
                    .map(|range| (unit, range))
            }
            _ => None,
        };
        own.into_iter().chain(window).collect()
    }

    /// For `unit`: how many of its MFC commands are queued, and one bit
    /// for each tag group with one of its transfers in the queue.
    ///
    /// [CBEA p:128 s:9.3.6] a tag group reads complete when it has no outstanding operations.
    pub(super) fn unit_dma_view(&self, unit: cellgov_event::UnitId) -> (u32, u32) {
        self.dma_queue.issuer_view(unit)
    }

    /// For `unit`: the sequence the queue gives its next command, and the
    /// sequence of the oldest queued transfer that moves bytes to or from
    /// the unit's local store, whoever issued it.
    ///
    /// [CBEA p:104 s:8.8] the multisource synchronization facility covers the transfers to or from the associated MFC.
    pub(super) fn mfc_transfer_view(&self, unit: cellgov_event::UnitId) -> (u64, Option<u64>) {
        let oldest = if self.dma_queue.is_empty() {
            None
        } else {
            self.dma_queue
                .pending_sequenced()
                .filter(|(_, c)| {
                    self.dma_local_store_ends(c)
                        .iter()
                        .any(|(owner, _)| *owner == unit)
                })
                .map(|(seq, _)| seq)
                .min()
        };
        (self.dma_queue.next_sequence(), oldest)
    }

    /// One bit for each tag group with a `unit` transfer in the queue.
    #[cfg(test)]
    pub(super) fn outstanding_dma_tags(&self, unit: cellgov_event::UnitId) -> u32 {
        self.unit_dma_view(unit).1
    }

    /// Land the queued transfers, whatever their scheduled time, for the
    /// final memory snapshot at scenario termination.
    ///
    /// The drain reaches a refused command in queue order. That command
    /// suspends its issuer's queue, and the issuer's later transfers never
    /// land.
    ///
    /// A held list the drain releases queues more transfers, which the
    /// next pass lands.
    ///
    /// A landing that a register file cannot settle ends the drain. That
    /// transfer and every later command stay queued, and the run stops
    /// ([`UnsettledHostWrite`]).
    pub fn drain_pending_dma(&mut self) {
        loop {
            let processed = self.drain_dma_queue(GuestTicks::new(u64::MAX), None);
            for raised in processed.raised {
                self.record_mfc_exception(raised);
            }
            let due = processed.completions;
            let mut fronts = processed.fronts.into_iter().peekable();
            for (i, (c, payload)) in due.iter().enumerate() {
                self.land_refused_fronts(&mut fronts, i);
                self.apply_dma_transfer(c, payload.as_deref());
            }
            self.land_refused_fronts(&mut fronts, usize::MAX);
            if due.is_empty() || !self.start_held_lists(due.iter().map(|(c, _)| c.issuer())) {
                return;
            }
        }
    }
}

#[cfg(test)]
#[path = "tests/dma_space_tests.rs"]
mod dma_space_tests;

#[cfg(test)]
#[path = "tests/dma_shared_view_tests.rs"]
mod dma_shared_view_tests;

#[cfg(test)]
#[path = "tests/dma_invalidation_tests.rs"]
mod dma_invalidation_tests;

#[cfg(test)]
#[path = "tests/dma_translation_tests.rs"]
mod dma_translation_tests;

#[cfg(test)]
#[path = "tests/dma_ordering_tests.rs"]
mod dma_ordering_tests;

#[cfg(test)]
#[path = "tests/dma_held_list_tests.rs"]
mod dma_held_list_tests;

#[cfg(test)]
#[path = "tests/dma_get_unlanded_tests.rs"]
mod dma_get_unlanded_tests;

#[cfg(test)]
#[path = "tests/dma_probe_reach_tests.rs"]
mod dma_probe_reach_tests;

#[cfg(test)]
#[path = "tests/dma_owned_reach_tests.rs"]
mod dma_owned_reach_tests;

#[cfg(test)]
#[path = "tests/dma_owned_count_tests.rs"]
mod dma_owned_count_tests;
