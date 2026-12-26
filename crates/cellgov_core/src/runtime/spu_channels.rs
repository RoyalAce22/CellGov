//! The channel access registers in the area of a physical SPU:
//! `SPU_ChnlIndex`, `SPU_ChnlCnt` and `SPU_ChnlData`.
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
//! Facts: `topic:hw.spu.area_reset`, `topic:hw.spu.area_start`.

use cellgov_exec::{ChannelPort, ProblemStateError, SignalNotifier};
use cellgov_ps3_abi::hw::spu::{
    MFC_CMD, SPU_RD_EVENT_STAT, SPU_RD_IN_MBOX, SPU_RD_SIG_NOTIFY_1, SPU_RD_SIG_NOTIFY_2,
    SPU_WR_EVENT_MASK,
};
use cellgov_ps3_abi::hw::spu_area::{
    spu_channel_port, SpuChannelData, SpuChannelPort, SPU_CHANNEL_PORTS, SPU_CHNL_INDEX_RESET,
};
use cellgov_sync::MailboxId;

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
        let channel = match register {
            SignalNotifier::One => SPU_RD_SIG_NOTIFY_1,
            SignalNotifier::Two => SPU_RD_SIG_NOTIFY_2,
        };
        self.data |= 1 << channel;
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
        let Some(area) = self.spu_areas.0.get_mut(&spu) else {
            return Err(ProblemStateError::UnknownUnit);
        };
        let (unit, channel) = (area.unit, area.channels.index);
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
        // No source gives the count before the first store, so the store can
        // change it from 0.
        if first && half == ChannelHalf::Count && word != 0 {
            self.note_spu_channel_event(spu);
        }
        Ok(())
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

    /// Records that no source gives the event status of `spu` after a store
    /// that can raise an event.
    ///
    /// Such a store reaches the inbound mailbox, a signal notification
    /// register or a channel count. The unit looks for its events only when
    /// it runs. The count of the event status stays known while the event
    /// mask is 0.
    ///
    /// [CBEA p:150 s:9.11.1] the count of the inbound mailbox, of a signal channel or of MFC_WrMSSyncReq that changes from 0 sets the event.
    pub(super) fn note_spu_channel_event(&mut self, spu: u64) {
        let Some(area) = self.spu_areas.0.get(&spu) else {
            return;
        };
        let mask = self.spu_channel_word(area, SPU_WR_EVENT_MASK, ChannelHalf::Data);
        if let Some(area) = self.spu_areas.0.get_mut(&spu) {
            area.channels.data &= !(1 << SPU_RD_EVENT_STAT);
            if mask != Some(0) {
                area.channels.counts &= !(1 << SPU_RD_EVENT_STAT);
            }
        }
    }
}
