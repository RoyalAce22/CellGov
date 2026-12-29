//! The SPE problem-state operations another processor performs on a
//! unit, the refusals they can meet, and the set of channel words that no
//! source gives.

use cellgov_mem::lanes::{LaneValue, ObjectLanes};
use cellgov_ps3_abi::hw::spu::{event, SPU_RD_EVENT_STAT};

/// One of the two SPU signal-notification registers.
///
/// [CBEA p:101 s:8.7] each SPU has two independent signal-notification facilities, each one register and one channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SignalNotifier {
    /// `SPU_Sig_Notify_1`, read by channel x'3'.
    One,
    /// `SPU_Sig_Notify_2`, read by channel x'4'.
    Two,
}

/// One half of an SPU channel, as another processor reaches it, with the
/// channel's number.
///
/// [CBEA p:236 s:16.3] privileged software saves and restores a channel's count and its data through separate registers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ChannelPort {
    /// The channel count, which `SPU_ChnlCnt` reaches.
    Count(u8),
    /// The channel data, which `SPU_ChnlData` reaches.
    Data(u8),
}

/// The halves of the SPU channels whose word no source gives.
///
/// The set holds only channels below 32. The word of each other channel
/// has a source.
///
/// The data of `SPU_RdEventStat` is the pending event register. The set
/// keeps that register event by event, because the SPU can use one event of
/// it without the others.
///
/// [CBE-Handbook p:443 s:17.1.4] a read of a reserved channel returns zeros.
/// [CBEA p:237 s:16.3.2] the data port of channel x'0' reaches the pending event register.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct UnsourcedChannels {
    /// One bit for each channel, by the channel's number.
    counts: u32,
    /// As `counts`. The bit of `SPU_RdEventStat` is always 0.
    data: u32,
    /// The events for which no source says whether they are pending.
    events: u32,
}

impl UnsourcedChannels {
    fn half(&mut self, port: ChannelPort) -> (&mut u32, u32) {
        let bit = |channel: u8| 1u32.checked_shl(u32::from(channel)).unwrap_or(0);
        match port {
            ChannelPort::Count(channel) => (&mut self.counts, bit(channel)),
            ChannelPort::Data(SPU_RD_EVENT_STAT) => (&mut self.events, event::ALL),
            ChannelPort::Data(channel) => (&mut self.data, bit(channel)),
        }
    }

    /// Whether no source gives the word of `port`.
    pub fn contains(mut self, port: ChannelPort) -> bool {
        let (half, bits) = self.half(port);
        *half & bits != 0
    }

    /// Records that no source gives the word of `port`.
    pub fn insert(&mut self, port: ChannelPort) {
        let (half, bits) = self.half(port);
        *half |= bits;
    }

    /// Records that a source gives the word of `port`.
    pub fn remove(&mut self, port: ChannelPort) {
        let (half, bits) = self.half(port);
        *half &= !bits;
    }

    /// The events for which no source says whether they are pending.
    pub fn events(self) -> u32 {
        self.events
    }

    /// Records that no source says whether `events` are pending.
    pub fn insert_events(&mut self, events: u32) {
        self.events |= events & event::ALL;
    }

    /// Records that a source says whether `events` are pending.
    pub fn remove_events(&mut self, events: u32) {
        self.events &= !events;
    }
}

impl LaneValue for UnsourcedChannels {
    fn lanes(&self, lanes: &mut ObjectLanes) {
        for (slot, word) in (0..).zip([self.counts, self.data, self.events]) {
            lanes.lane(1, slot, u64::from(word));
        }
    }
}

/// The unread messages in an SPU's outbound mailboxes.
///
/// Facts: `hw.spu.mailboxes.outbound_status`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct OutMailboxes {
    /// The `SPU_Out_Mbox` message.
    pub out_mbox: Option<u32>,
    /// The `SPU_Out_Intr_Mbox` message.
    pub out_intr_mbox: Option<u32>,
}

/// Why a unit refused a problem-state operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ProblemStateError {
    /// The unit has no SPE problem-state registers.
    #[error("unit has no SPE problem state")]
    NoProblemState,
    /// The runtime holds no unit with the id.
    #[error("no unit with that id")]
    UnknownUnit,
    /// A `Finished` status override holds the unit, as a process exit
    /// sets for every unit of the process.
    #[error("unit is retired by a status override")]
    Retired,
    /// The operation needs a stopped SPU and the SPU is running.
    #[error("SPU is running")]
    Running,
    /// CellGov refused the unit, so it neither runs nor holds an
    /// architected stopped state.
    #[error("unit is refused by CellGov")]
    Refused,
}
