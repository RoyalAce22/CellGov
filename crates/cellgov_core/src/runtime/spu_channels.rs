//! The channel access registers in the area of a physical SPU:
//! `SPU_ChnlIndex`, `SPU_ChnlCnt` and `SPU_ChnlData`. Also the loads of
//! `SPU_Out_Mbox` and `SPU_Out_Intr_Mbox`, which free a channel.
//!
//! `SPU_ChnlIndex` selects a channel, and the other two registers reach its
//! count and its data. The SPU unit behind the area holds the channels, and
//! the mailbox registry holds the inbound mailbox. The area holds the index
//! and which counts and data a source gives.
//!
//! The model takes a store of one count to `SPU_ChnlCnt`: the count of an
//! empty channel. A different count needs an entry in the channel, and no
//! store gives one.
//!
//! CellGov chose these times, and no source gives them:
//! - A store takes effect at the end of its step, after each event due by
//!   then.
//! - A load of an outbound mailbox takes the message at the end of its step,
//!   after each event due by then. An SPU that waits to write the mailbox
//!   runs on from the end of that step.
//! - A queued event that is later than the clock of a runnable unit comes
//!   after the store. So does a decrementer event of an SPU that waits, if it
//!   is also later than the SPU's clock.
//! - A decrementer event of an SPU that runs comes after the store if it is
//!   later than the store or than the SPU's clock.
//! - A decrementer event of a stopped SPU comes before the store if it is
//!   not later than the SPU's clock, even if it is later than the step.
//! - A decrementer event that an SPU already looked at in its own step comes
//!   before the store.
//! - A store that halts the decrementer stops the count at the end of the
//!   step. If a look at the count was at a later time, the count stops there.
//!   The look at an SPU that waits or is stopped is never below its clock.
//! - An SPU that waits for an event reads the event status after a store
//!   that ends the event in the same commit.
//!
//! An access can miss an event that an earlier instruction of its own step
//! orders before it. A load gets the channels as they were at the start
//! of the step. A decrementer event of an SPU that runs or waits can come
//! after a store of the step.
//!
//! Facts: `topic:hw.spu.area_reset`, `topic:hw.spu.area_start`.

use cellgov_event::UnitId;
use cellgov_exec::{
    ChannelPort, ExecutionContext, ProblemStateError, SignalNotifier, StallWake, UnitStatus,
};
use cellgov_ps3_abi::hw::spu::{
    event, MFC_CMD, MFC_RD_LIST_STALL_STAT, MFC_RD_TAG_STAT, MFC_WR_MSSYNC_REQ, SPU_RD_EVENT_STAT,
    SPU_RD_IN_MBOX, SPU_RD_SIG_NOTIFY_1, SPU_RD_SIG_NOTIFY_2, SPU_WR_EVENT_MASK,
    SPU_WR_OUT_INTR_MBOX, SPU_WR_OUT_MBOX,
};
use cellgov_ps3_abi::hw::spu_area::{
    spu_channel_port, SpuChannelData, SpuChannelPort, SPU_CHANNEL_PORTS, SPU_CHNL_INDEX_RESET,
};
use cellgov_sync::MailboxId;
use cellgov_time::GuestTicks;

use super::spaces::{resolve_unit_memory, resolve_unit_reservations};
use super::spu_area::{SpuArea, SpuAreaRefusal};
use super::Runtime;

/// The bits of `SPU_ChnlIndex` that a store can set. No source gives what
/// a store of a higher bit leaves.
///
/// [CBEA p:236 s:16.3.1] the number of bits that the register implements is implementation dependent.
/// [CBEA p:238 s:16.3.3] software initializes the count of channel x'1E' through the register, so it implements 5 bits or more.
pub(super) const CHANNEL_NUMBER_BITS: u64 = 0x1F;

/// The half of the selected channel that a register reaches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ChannelHalf {
    Count,
    Data,
}

impl ChannelHalf {
    fn port(self, channel: u8) -> ChannelPort {
        match self {
            Self::Count => ChannelPort::Count(channel),
            Self::Data => ChannelPort::Data(channel),
        }
    }
}

/// One of the two mailboxes that the SPU writes and the kernel reads. Each
/// holds one message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum OutboundMailbox {
    /// The mailbox of `SPU_Out_Mbox`.
    Message,
    /// The mailbox of `SPU_Out_Intr_Mbox`.
    Interrupt,
}

impl OutboundMailbox {
    /// The channel that the SPU writes.
    fn channel(self) -> u8 {
        match self {
            Self::Message => SPU_WR_OUT_MBOX,
            Self::Interrupt => SPU_WR_OUT_INTR_MBOX,
        }
    }
}

/// The channel access state of an area.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct ChannelAccess {
    /// The word of `SPU_ChnlIndex`.
    pub(super) index: u8,
    /// The channels whose count a source gives, one bit each.
    pub(super) counts: u32,
    /// The channels whose data a source gives, one bit each.
    pub(super) data: u32,
    /// An access to `SPU_ChnlData` reached the oldest entry of the inbound
    /// mailbox after the last store to `SPU_ChnlIndex`.
    pub(super) past_oldest: bool,
}

impl Default for ChannelAccess {
    /// The state after lv1's reset.
    fn default() -> Self {
        let given = |holds: fn(&SpuChannelPort) -> bool| {
            let rows = SPU_CHANNEL_PORTS.iter().filter(|row| holds(row));
            rows.fold(0, |bits, row| bits | 1 << row.channel)
        };
        Self {
            index: SPU_CHNL_INDEX_RESET,
            counts: given(|row| row.reset_count),
            data: given(|row| row.reset_data),
            past_oldest: false,
        }
    }
}

impl ChannelAccess {
    /// Selects the channel `index` and, in the inbound mailbox, the oldest
    /// entry.
    pub(super) fn select(&mut self, index: u8) {
        self.index = index;
        self.past_oldest = false;
    }

    fn given(&mut self, half: ChannelHalf) -> &mut u32 {
        match half {
            ChannelHalf::Count => &mut self.counts,
            ChannelHalf::Data => &mut self.data,
        }
    }

    /// Records that a store in overwrite mode gave the word of `register`.
    ///
    /// A store in OR mode keeps the earlier bits of the word, so it gives
    /// no word by itself.
    pub(super) fn signal_overwritten(&mut self, register: SignalNotifier) {
        self.data |= 1 << signal_channel(register);
    }
}

/// The channel that reads the signal notification register `register`.
pub(super) fn signal_channel(register: SignalNotifier) -> u8 {
    match register {
        SignalNotifier::One => SPU_RD_SIG_NOTIFY_1,
        SignalNotifier::Two => SPU_RD_SIG_NOTIFY_2,
    }
}

/// The event that a count of `channel` sets when a store changes it from 0.
/// A channel whose count no store raises gives every event.
///
/// [CBEA p:150 s:9.11.1] hardware finds these events in the counts of their channels.
fn channel_event(channel: u8) -> u32 {
    match channel {
        SPU_RD_SIG_NOTIFY_1 => event::S1,
        SPU_RD_SIG_NOTIFY_2 => event::S2,
        MFC_WR_MSSYNC_REQ => event::MS,
        SPU_WR_OUT_MBOX => event::LE,
        SPU_RD_IN_MBOX => event::MB,
        SPU_WR_OUT_INTR_MBOX => event::ME,
        _ => event::ALL,
    }
}

/// The row of `channel` when CellGov answers its `half`.
fn answered(channel: u8, half: ChannelHalf) -> Option<&'static SpuChannelPort> {
    spu_channel_port(channel).filter(|row| match half {
        ChannelHalf::Count => row.empty_count.is_some(),
        ChannelHalf::Data => row.data.is_some(),
    })
}

impl Runtime {
    /// The word that `half` of `channel` holds now, whether or not a
    /// source gives it.
    fn spu_channel_word(&self, area: &SpuArea, channel: u8, half: ChannelHalf) -> Option<u32> {
        if channel == SPU_RD_IN_MBOX {
            let mailbox = self.mailbox_registry.get(MailboxId::new(area.unit.raw()))?;
            return Some(match half {
                ChannelHalf::Count => mailbox.len() as u32,
                ChannelHalf::Data => mailbox.peek().unwrap_or(0),
            });
        }
        let unit = self.registry.unit(area.unit).ok()?;
        unit.read_channel_port(half.port(channel)).ok()?
    }

    /// The word that a load of `half` of the selected channel gives, and
    /// the bits of it that a source gives.
    pub(super) fn load_spu_channel(&self, area: &SpuArea, half: ChannelHalf) -> (u64, u64) {
        let ChannelAccess {
            index,
            counts,
            data,
            past_oldest,
        } = area.channels;
        let given = match half {
            ChannelHalf::Count => counts,
            // [CBEA p:237 s:16.3.2] successive accesses to the data port of a queue reach successively newer entries.
            // The model gives only the oldest entry.
            ChannelHalf::Data if index == SPU_RD_IN_MBOX && past_oldest => 0,
            ChannelHalf::Data => data,
        };
        let word = answered(index, half).and_then(|_| self.spu_channel_word(area, index, half));
        match word {
            Some(word) if given >> index & 1 != 0 => (u64::from(word), u64::MAX),
            _ => (0, 0),
        }
    }

    /// Whether the model answers an access to `half` of the selected
    /// channel: a store of the word in `store`, or a load.
    ///
    /// A load of a word that no source gives passes here. The caller finds
    /// it with [`Self::load_spu_channel`].
    pub(super) fn check_spu_channel(
        &self,
        area: &SpuArea,
        half: ChannelHalf,
        store: Option<u64>,
    ) -> Result<(), SpuAreaRefusal> {
        let channel = area.channels.index;
        let row = answered(channel, half).ok_or(SpuAreaRefusal::UnmodelledChannel(channel))?;
        let Some(value) = store else {
            return Ok(());
        };
        let word = u32::try_from(value)
            .map_err(|_| SpuAreaRefusal::StoreBits(value & !u64::from(u32::MAX)))?;
        let empty = || self.spu_channel_word(area, channel, ChannelHalf::Count) == row.empty_count;
        let taken = match half {
            // The MFC's commands set the count of free slots in its command
            // queue, so a store can only repeat that count.
            ChannelHalf::Count => Some(word) == row.empty_count && (channel != MFC_CMD || empty()),
            ChannelHalf::Data => match row.data {
                Some(SpuChannelData::Bits(bits)) => match word & !bits {
                    0 => true,
                    other => return Err(SpuAreaRefusal::StoreBits(u64::from(other))),
                },
                Some(SpuChannelData::Zero) => word == 0 && empty(),
                None => false,
            },
        };
        if taken {
            Ok(())
        } else {
            Err(SpuAreaRefusal::ChannelStore {
                channel,
                value: word,
            })
        }
    }

    /// Land the checked store of `word` to `half` of the selected channel
    /// of `spu`.
    pub(super) fn land_spu_channel_store(
        &mut self,
        spu: u64,
        half: ChannelHalf,
        word: u32,
    ) -> Result<(), ProblemStateError> {
        let Some(channel) = self.spu_areas.0.get(&spu).map(|area| area.channels.index) else {
            return Err(ProblemStateError::UnknownUnit);
        };
        let counted_0 = self.spu_channel_counts_0(spu, channel);
        let Some(area) = self.spu_areas.0.get_mut(&spu) else {
            return Err(ProblemStateError::UnknownUnit);
        };
        let unit = area.unit;
        if channel == SPU_RD_IN_MBOX {
            // The checked count is 0, and the checked data is the 0 of an
            // empty mailbox.
            if let Some(mut mailbox) = self.mailbox_registry.get_mut(MailboxId::new(unit.raw())) {
                while mailbox.try_receive().is_some() {
                    // No source gives the data that a removed message leaves.
                    area.channels.data &= !(1 << SPU_RD_IN_MBOX);
                }
            }
            // [CBEA p:237 s:16.3.2] a second access with no store of the index reaches the entry after the oldest one.
            if half == ChannelHalf::Data && core::mem::replace(&mut area.channels.past_oldest, true)
            {
                return Ok(());
            }
        } else if !self
            .registry
            .unit_mut(unit)?
            .write_channel_port(half.port(channel), word)?
        {
            return Err(ProblemStateError::Refused);
        }
        let given = area.channels.given(half);
        let first = *given >> channel & 1 == 0;
        *given |= 1 << channel;
        // No event follows a data store, or a store to the count of the event
        // status.
        // [CBEA p:237 s:16.3.2] a data store does not change the count and causes no channel activity.
        if half == ChannelHalf::Data || channel == SPU_RD_EVENT_STAT {
            return Ok(());
        }
        self.follow_spu_channel_count_store(spu, channel, word, first, counted_0);
        Ok(())
    }

    /// Follows a store of `word` to the count of `channel` of `spu`: drops
    /// the words that the store makes stale, raises the events and wakes a
    /// stalled unit. `first` says that no store reached the count before,
    /// and `counted_0` that the channel counted 0 before the store.
    ///
    /// CellGov chose to raise the channel event and wake the unit with no
    /// delay, at the commit of the store.
    fn follow_spu_channel_count_store(
        &mut self,
        spu: u64,
        channel: u8,
        word: u32,
        first: bool,
        counted_0: bool,
    ) {
        let Some(area) = self.spu_areas.0.get_mut(&spu) else {
            return;
        };
        let unit = area.unit;
        // The unit drops the status word of these channels with the count.
        // [CBEA p:238 s:16.3.3] the register changes only the count.
        if !counted_0 && matches!(channel, MFC_RD_TAG_STAT | MFC_RD_LIST_STALL_STAT) {
            area.channels.data &= !(1 << channel);
        }
        // No source gives the count before the first store, so no source
        // says whether the store changes it from 0.
        let unsure = first && word != 0;
        if unsure {
            area.channels.data &= !(1 << SPU_RD_EVENT_STAT);
        }
        let rose = unsure || (counted_0 && word != 0);
        self.raise_spu_channel_events(spu, rose.then_some(channel));
        let wake = match channel {
            MFC_WR_MSSYNC_REQ => StallWake::MultisourceSync,
            SPU_WR_OUT_MBOX | SPU_WR_OUT_INTR_MBOX => StallWake::OutboundMailboxRead,
            _ => return,
        };
        if counted_0 {
            self.wake_if_stall_ends(unit, wake, false);
        }
    }

    /// Whether `channel` of `spu` counts 0 now.
    pub(super) fn spu_channel_counts_0(&self, spu: u64, channel: u8) -> bool {
        let area = self.spu_areas.0.get(&spu);
        area.and_then(|area| self.spu_channel_word(area, channel, ChannelHalf::Count)) == Some(0)
    }

    /// Records a committed load of the selected channel's data of `spu`.
    pub(super) fn note_spu_channel_data_load(&mut self, spu: u64) {
        let Some(area) = self.spu_areas.0.get_mut(&spu) else {
            return;
        };
        if area.channels.index == SPU_RD_IN_MBOX {
            area.channels.past_oldest = true;
            self.project_spu_area(spu);
        }
    }

    /// The message that `mailbox` of `unit` holds.
    pub(super) fn spu_outbound_message(
        &self,
        unit: UnitId,
        mailbox: OutboundMailbox,
    ) -> Option<u32> {
        let held = self.registry.get(unit)?.out_mailboxes()?;
        match mailbox {
            OutboundMailbox::Message => held.out_mbox,
            OutboundMailbox::Interrupt => held.out_intr_mbox,
        }
    }

    /// Takes the message that a committed load read from `mailbox` of `spu`.
    /// This raises the event of the freed channel, and wakes an SPU that
    /// waits to write it.
    ///
    /// The caller checked the load with [`Self::refused_spu_area_access`].
    /// The runtime logs a load of an empty mailbox as a broken invariant.
    ///
    /// [CBEA p:98 s:8.6.1] [CBEA p:231 s:15.12] a read of the register sets the mailbox available event.
    pub(super) fn take_spu_outbound_message(&mut self, spu: u64, mailbox: OutboundMailbox) {
        let Some(unit) = self.spu_areas.0.get(&spu).map(|area| area.unit) else {
            return;
        };
        self.note_problem_state_access(unit);
        let taken = match mailbox {
            OutboundMailbox::Message => self.read_unit_out_mbox(unit),
            OutboundMailbox::Interrupt => self.read_unit_out_intr_mbox(unit),
        };
        if !matches!(taken, Ok(Some(_))) {
            self.lv2_host.log_invariant_break(
                "runtime.spu_area_mailbox_load_refused",
                format_args!("physical SPU {spu} gave a load of {mailbox:?} {taken:?}"),
            );
            return;
        }
        self.raise_spu_channel_events(spu, Some(mailbox.channel()));
        self.project_spu_area(spu);
    }

    /// Brings the channels of `spu` up to `tick`: the counts that its MFC
    /// and its mailbox give, and each event that occurred since the last
    /// look at them. The windows of the area do not change.
    ///
    /// The look at the unit is at one of these ticks:
    /// - for a runnable unit, `tick` or its clock if that is lower. The unit
    ///   finds each later zero crossing of its decrementer in its own steps;
    /// - for a blocked unit, `tick` or the lowest runnable clock if that is
    ///   lower, because an event that is still queued can wake the unit then;
    /// - `tick` for a stopped unit.
    ///
    /// The look at a blocked or a stopped unit is never below its clock.
    ///
    /// [CBEA p:150 s:9.11.1] a count that changes from 0 sets the event of its channel, and so does a decrementer that passes 0.
    /// [CBEA p:139 s:9.7] only the acknowledge procedure or `MFC_CNTL[Dh]` stops the decrementer, so it runs while the SPU is stopped.
    pub(super) fn refresh_spu_channels(&mut self, spu: u64, tick: GuestTicks) {
        let Some(unit) = self.spu_areas.0.get(&spu).map(|area| area.unit) else {
            return;
        };
        let clock = self.registry.clock(unit);
        let at = match self.registry.effective_status(unit) {
            Some(UnitStatus::Runnable) => clock.min(tick),
            Some(UnitStatus::Blocked) => {
                let lowest = self.registry.lowest_runnable_clock();
                lowest.map_or(tick, |lowest| lowest.min(tick)).max(clock)
            }
            _ => tick.max(clock),
        };
        // The refresh takes a lost reservation from the unit, so a unit that
        // waits for the event wakes first.
        self.wake_reservation_lost_waiters();
        let (queued, tags) = self.unit_dma_view(unit);
        let (next_sequence, oldest) = self.mfc_transfer_view(unit);
        let (barrier_tags, queue_barrier) = self.dma_queue.issuer_barriers(unit);
        let mailbox = self.mailbox_registry.get(MailboxId::new(unit.raw()));
        let inbound: Vec<u32> =
            mailbox.map_or_else(Vec::new, |queue| queue.iter().copied().collect());
        let memory = resolve_unit_memory(&self.memory, &self.spaces, unit);
        let ctx = ExecutionContext::new(memory)
            .with_current_tick(at)
            .with_reservations(resolve_unit_reservations(
                &self.reservations,
                &self.spaces,
                unit,
            ))
            .with_outstanding_dma_tags(tags)
            .with_list_stall_tags(self.dma_queue.stall_notify_tags(unit))
            .with_dma_queue_occupancy(queued)
            .with_dma_barriers(barrier_tags, queue_barrier)
            .with_mfc_transfer_view(next_sequence, oldest)
            .with_inbound_mailbox(&inbound);
        if let Some(target) = self.registry.get_mut(unit) {
            target.refresh_channels(&ctx);
        }
    }

    /// Shows the channels of each started SPU as they are at `tick`, before
    /// `reader` takes the step that starts then. A load of that step can
    /// read them.
    ///
    /// The step reads one frozen view of memory, so an event that occurs
    /// during the step shows in the next one.
    pub(super) fn show_spu_channels(&mut self, reader: UnitId, tick: GuestTicks) {
        let areas = self.spu_areas.0.iter();
        let started: Vec<u64> = areas
            .filter(|(_, area)| area.started && !area.released && area.unit != reader)
            .map(|(&spu, _)| spu)
            .collect();
        for spu in started {
            self.refresh_spu_channels(spu, tick);
            self.project_spu_area(spu);
        }
    }

    /// Raises the events of `spu` after a store that changes the count of a
    /// channel. `risen` is that channel if the store possibly changes its
    /// count from 0.
    ///
    /// [CBEA p:150 s:9.11.1] the count of the inbound mailbox, of a signal channel or of MFC_WrMSSyncReq that changes from 0 sets the event.
    pub(super) fn raise_spu_channel_events(&mut self, spu: u64, risen: Option<u8>) {
        self.refresh_spu_channels(spu, self.time);
        if risen.is_some_and(|channel| !self.spu_event_count_decided(spu, channel)) {
            if let Some(area) = self.spu_areas.0.get_mut(&spu) {
                area.channels.counts &= !(1 << SPU_RD_EVENT_STAT);
            }
        }
    }

    /// Whether the sources decide the count of the event status of `spu`
    /// after the event of `channel`.
    ///
    /// A disabled event leaves the count. An enabled event that was not
    /// pending sets the count to 1. The sources disagree on an enabled event
    /// that was pending before: the unit then leaves the count at 0.
    ///
    /// [CBEA p:146 s:9.11] a transition of a bit from 0 to 1 in SPU_RdEventStat increments its count.
    /// [CBEA p:147 s:9.11.1] an event whose bit in the mask is 1 sets the count to 1.
    fn spu_event_count_decided(&self, spu: u64, channel: u8) -> bool {
        let Some(area) = self.spu_areas.0.get(&spu) else {
            return false;
        };
        let mask = self.spu_channel_word(area, SPU_WR_EVENT_MASK, ChannelHalf::Data);
        if mask.is_some_and(|mask| mask & channel_event(channel) == 0) {
            return true;
        }
        let pending_given = area.channels.data >> SPU_RD_EVENT_STAT & 1 != 0;
        let count = self.spu_channel_word(area, SPU_RD_EVENT_STAT, ChannelHalf::Count);
        pending_given && count == Some(1)
    }
}
