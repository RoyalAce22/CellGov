//! Which channel words of an SPU behind the area of a physical SPU have a
//! source.
//!
//! A word gets its source from lv1's reset, from a store of the kernel, from
//! a write of another processor or from a step of the SPU. An instruction of
//! the SPU stops by name when its result depends on a word with no source.
//! The runtime uses the same marks for the loads of the kernel. Each word of
//! an SPU behind no area has a source.

use cellgov_exec::{ChannelPort, UnsourcedChannels};
use cellgov_ps3_abi::hw::spu::{
    event, MFC_RD_ATOMIC_STAT, MFC_RD_LIST_STALL_STAT, MFC_RD_TAG_STAT, SPU_RD_DEC,
    SPU_RD_EVENT_STAT, SPU_RD_IN_MBOX,
};
use cellgov_ps3_abi::hw::spu_area::SPU_CHANNEL_PORTS;

use super::SpuState;
use ChannelPort::{Count, Data};

/// The words that lv1's reset does not give.
///
/// The reset stores nothing to `SPU_RdDec`, so the first count of the
/// decrementer has no source.
///
/// Facts: `hw.spu.area_reset.channel_counts`, `hw.spu.area_reset.channel_data`.
pub(super) fn after_reset() -> UnsourcedChannels {
    let mut unsourced = UnsourcedChannels::default();
    for row in SPU_CHANNEL_PORTS {
        if row.empty_count.is_some() && !row.reset_count {
            unsourced.insert(Count(row.channel));
        }
        if row.data.is_some() && !row.reset_data {
            unsourced.insert(Data(row.channel));
        }
    }
    unsourced.insert(Data(SPU_RD_DEC));
    unsourced
}

impl SpuState {
    /// The channel words that no source gives now.
    ///
    /// An entry that a channel holds gives the word, whatever the channel
    /// held before. The count of a channel that holds one entry at most is
    /// then 1. The data is the oldest entry.
    ///
    /// [CBE-Handbook p:445 s:17.1 Table 17-2] MFC_RdListStallStat and MFC_RdAtomicStat hold one entry at most, and SPU_RdInMbox holds 4.
    /// [CBEA p:128 s:9.3.6] the tag status channel holds the status of the last update.
    pub(crate) fn unsourced_channels(&self) -> UnsourcedChannels {
        let Some(area) = &self.area else {
            return UnsourcedChannels::default();
        };
        let mut unsourced = area.unsourced;
        let channels = &self.channels;
        let stalled = channels.list_stall_status != 0;
        for (held, port) in [
            (channels.event_count, Count(SPU_RD_EVENT_STAT)),
            (stalled, Count(MFC_RD_LIST_STALL_STAT)),
            (channels.atomic_status_ready, Count(MFC_RD_ATOMIC_STAT)),
            (channels.tag_status_read.is_some(), Data(MFC_RD_TAG_STAT)),
            (!channels.in_mbox.is_empty(), Data(SPU_RD_IN_MBOX)),
        ] {
            if held {
                unsourced.remove(port);
            }
        }
        unsourced
    }

    /// Whether a source gives the word of `port`.
    #[inline]
    pub(crate) fn has_source(&self, port: ChannelPort) -> bool {
        self.area.is_none() || !self.unsourced_channels().contains(port)
    }

    /// The events for which no source says whether they are pending. The
    /// pending-event register of the model holds 0 for each of them.
    pub(crate) fn unsourced_events(&self) -> u32 {
        self.area.as_ref().map_or(0, |area| area.unsourced.events())
    }

    /// Records whether a source gives the word of `port` from now on.
    #[inline]
    pub(crate) fn mark_channel(&mut self, port: ChannelPort, sourced: bool) {
        if let Some(area) = &mut self.area {
            if sourced {
                area.unsourced.remove(port);
            } else {
                area.unsourced.insert(port);
            }
        }
    }

    /// Records that a source says whether `events` are pending.
    #[inline]
    pub(super) fn mark_events(&mut self, events: u32) {
        if let Some(area) = &mut self.area {
            area.unsourced.remove_events(events);
        }
    }

    /// Records that `events` possibly occurred, and no source says whether
    /// they did.
    pub(crate) fn note_possible_events(&mut self, events: u32) {
        let pending = self.channels.pending_events;
        if let Some(area) = &mut self.area {
            area.unsourced.insert_events(events & !pending);
        }
        if self.channels.event_mask & events != 0 {
            self.mark_channel(Count(SPU_RD_EVENT_STAT), false);
        }
    }

    /// Takes the stall-and-notify event out of the `rising` events when no
    /// source gave the count of its channel before the rise. The event is
    /// then only possible.
    pub(super) fn split_unsure_list_stall(&mut self, rising: u32) -> u32 {
        let count = Count(MFC_RD_LIST_STALL_STAT);
        let unsourced = self.area.as_ref();
        if rising & event::SN == 0 || !unsourced.is_some_and(|area| area.unsourced.contains(count))
        {
            return rising;
        }
        self.mark_channel(count, true);
        self.note_possible_events(event::SN);
        rising & !event::SN
    }
}

#[cfg(test)]
#[path = "tests/channel_source_tests.rs"]
mod tests;
