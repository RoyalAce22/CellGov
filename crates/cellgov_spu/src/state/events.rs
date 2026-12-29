//! The event sources, the decrementer, and the guest clock of a unit.

use cellgov_exec::ChannelPort;
use cellgov_ps3_abi::hw::spu::{event, SPU_RD_EVENT_STAT};

use super::SpuState;

impl SpuState {
    /// The event sources whose channel count is nonzero now, one event
    /// bit each.
    ///
    /// [CBEA p:149 s:9.11.1] Tg follows the MFC_RdTagStat count.
    /// [CBEA p:149 s:9.11.1] Qv is the MFC SPU command queue going from full to not full: the MFC_Cmd count rising from 0.
    /// [CBEA p:149 s:9.11.1] Sn is the MFC meeting a list element with the stall-and-notify flag set.
    /// [CBEA p:150 s:9.11.1] Mb, S1, S2 and Ms follow the SPU_RdInMbox, signal-notification and MFC_WrMSSyncReq counts.
    /// [CBEA p:161 s:9.12.6] Me is the SPU_WrOutIntrMbox count changing from 0 (full) to nonzero.
    /// [CBEA p:162 s:9.12.7] Le is the SPU_WrOutMbox count changing from 0 (full) to nonzero.
    ///
    /// No source here raises the privileged attention event A.
    ///
    /// Facts: `hw.spu.events.attention_control`, `hw.spu.events.thread_attention`.
    fn event_source_levels(&self) -> u32 {
        use cellgov_ps3_abi::hw::spu::event;
        let c = &self.channels;
        let level = |on: bool, bit: u32| if on { bit } else { 0 };
        level(c.tag_status_read.is_some(), event::TG)
            | level(c.cmd_queue_free > 0, event::QV)
            | level(c.list_stall_status != 0, event::SN)
            | level(!c.in_mbox.is_empty(), event::MB)
            | level(self.signals[0].pending, event::S1)
            | level(self.signals[1].pending, event::S2)
            | level(c.mssync_tracking.is_none(), event::MS)
            | level(c.out_mbox.is_none(), event::LE)
            | level(c.out_intr_mbox.is_none(), event::ME)
    }

    /// Record the events whose source count changed from 0 to nonzero
    /// since the unit last looked.
    pub fn update_events(&mut self) {
        let levels = self.event_source_levels();
        let rising = levels & !self.channels.event_levels;
        self.channels.event_levels = levels;
        let rising = self.split_unsure_list_stall(rising);
        self.raise_events(rising);
        self.sample_decrementer();
    }

    /// Takes a write of `SPU_WrEventMask`.
    pub(crate) fn write_event_mask(&mut self, mask: u32) {
        self.write_event_state(self.channels.pending_events, mask);
    }

    /// Takes a write of `SPU_WrEventAck` that names `events`.
    ///
    /// [CBEA p:155 s:9.11.4] a 1 bit resets that pending event, enabled or not.
    pub(crate) fn acknowledge_events(&mut self, events: u32) {
        self.mark_events(events);
        let channels = &self.channels;
        self.write_event_state(channels.pending_events & !events, channels.event_mask);
    }

    /// Replaces the pending events and the mask. No source gives the count
    /// when only an event with no source can set it.
    fn write_event_state(&mut self, pending: u32, mask: u32) {
        if pending & mask == 0 && self.unsourced_events() & mask != 0 {
            self.mark_channel(ChannelPort::Count(SPU_RD_EVENT_STAT), false);
        }
        self.channels.set_event_state(pending, mask);
    }

    /// Replace the pending-event register as another processor does. A
    /// source whose count is nonzero now raises its event again only after
    /// the count goes back to 0.
    ///
    /// The caller first brings the unit up to the tick of the store
    /// ([`cellgov_exec::ExecutionUnit::refresh_channels`]). The store then
    /// replaces each event that occurred before it.
    ///
    /// [CBEA p:237 s:16.3.2] the store does not change the SPU_RdEventStat count.
    /// [CBEA p:150 s:9.11.1] an event is set when the count of its channel changes from 0.
    pub(crate) fn store_pending_events(&mut self, pending: u32) {
        self.channels.event_levels = self.event_source_levels();
        self.channels.pending_events = pending;
    }

    /// Set the guest tick of the instruction the unit runs next.
    pub fn set_clock(&mut self, now: cellgov_time::GuestTicks) {
        self.channels.clock = now;
    }

    /// The time base at the unit's clock.
    pub fn time_base(&self) -> u64 {
        crate::decrementer::time_base_at(self.channels.clock)
    }

    /// Raise Tm when the decrementer passed zero since the unit last
    /// looked.
    ///
    /// [CBEA p:150 s:9.11.1] the decrementer event is set when the most significant bit of the count changes from 0 to 1.
    pub fn sample_decrementer(&mut self) {
        let now = self.time_base();
        if self.channels.decrementer.advance(now) {
            // A step at an earlier tick finds no crossing here, so the
            // step that raises Tm reads the clock.
            self.note_clock_read();
            self.raise_events(cellgov_ps3_abi::hw::spu::event::TM);
        }
    }

    /// Mark the step in flight as one whose result depends on the guest
    /// clock.
    pub fn note_clock_read(&mut self) {
        self.channels.clock_read = true;
    }

    /// Whether the decrementer can still change the event state.
    ///
    /// It can while its count runs and one of these is true:
    ///
    /// - Tm is not pending.
    /// - Tm is enabled and the `SPU_RdEventStat` count is 0.
    ///
    /// While it can, a look at the event state reads the clock: a step at
    /// an earlier or a later tick can find the zero crossing on the other
    /// side of it.
    pub fn tm_can_rise(&self) -> bool {
        let channels = &self.channels;
        let raises_count = channels.event_mask & event::TM != 0 && !channels.event_count;
        channels.decrementer.running() && (channels.pending_events & event::TM == 0 || raises_count)
    }

    /// The guest tick at which the decrementer raises Tm, while Tm is
    /// enabled: the deadline a parked unit wakes at. A Tm that is still
    /// pending rises again.
    pub fn decrementer_event_tick(&self) -> Option<cellgov_time::GuestTicks> {
        if self.channels.event_mask & event::TM == 0 {
            return None;
        }
        self.channels.decrementer.crossing_tick()
    }
}
