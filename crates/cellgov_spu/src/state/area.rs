//! What an SPU behind the area of a physical SPU records beside its
//! architectural state.
//!
//! lv1's reset does not give the bytes of the local store. So the SPU
//! records which bytes something wrote, and stops before it uses a byte
//! that nothing wrote. The runtime shows the SPU's own stores to the
//! kernel, so the SPU also records which quadwords its instructions wrote.
//!
//! The runtime also takes what the translation of the SPU's MFC commands
//! changed.
//!
//! The record also marks the channel words that no source gives; see
//! `channel_source.rs`.
//!
//! The registers, the FPSCR and SRR0 have no such record. No source gives
//! what lv1's reset leaves in them, and CellGov starts them at 0, as
//! [`SpuState::new`] does.

use cellgov_exec::UnsourcedChannels;
use cellgov_mem::ByteRange;

use super::{channel_source, SpuState};

/// The bytes that one store instruction writes.
const QUADWORD: usize = 16;

/// What the MFC commands of a step leave for the runtime.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct MfcRecord {
    /// The word that the last translated command left in `MFC_DAR`.
    address: Option<u64>,
    /// The bytes of the page table that the translations changed.
    entry_writes: Vec<(ByteRange, u8)>,
    /// The first byte of a list that nothing wrote.
    unsourced_read: Option<u32>,
    /// The effective address of each queued transfer that has no real
    /// address yet, in the order of the queue.
    untranslated: Vec<u64>,
}

/// The record of an SPU behind an area.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AreaRecord {
    /// One bit for each byte of the local store that something wrote.
    written: Vec<u64>,
    /// One bit for each quadword that the SPU's instructions wrote after
    /// the last [`SpuState::drain_stored_quadwords`].
    stored: Vec<u64>,
    /// `MFC_CNTL[Dh]` halts the decrementer.
    decrementer_halted: bool,
    /// The channel words that no source gives. An entry that a channel holds
    /// can give a word of this set; see [`SpuState::unsourced_channels`].
    pub(super) unsourced: UnsourcedChannels,
    mfc: MfcRecord,
}

impl AreaRecord {
    /// The record of an SPU whose local store has `ls_len` bytes.
    fn new(ls_len: usize) -> Self {
        Self {
            written: vec![0; ls_len.div_ceil(64)],
            stored: vec![0; ls_len.div_ceil(QUADWORD * 64)],
            decrementer_halted: false,
            unsourced: channel_source::after_reset(),
            mfc: MfcRecord::default(),
        }
    }

    fn mark_written(&mut self, at: usize) {
        self.written[at / 64] |= 1 << (at % 64);
    }
}

impl SpuState {
    /// Puts the SPU behind an area. No byte of the local store counts as
    /// written after the call.
    ///
    /// The model raises Le at the first look of a new context, because the
    /// kernel read an outbound mailbox message before the program started.
    /// Behind an area the kernel does that read itself, through the area. So
    /// this SPU starts with no such event.
    pub(crate) fn enter_area(&mut self) {
        self.channels.event_levels |= cellgov_ps3_abi::hw::spu::event::LE;
        self.area = Some(Box::new(AreaRecord::new(self.ls.len())));
    }

    pub(crate) fn behind_area(&self) -> bool {
        self.area.is_some()
    }

    /// The first byte of the `len` bytes at `at` that nothing wrote. An SPU
    /// behind no area has no such byte. The range does not wrap.
    #[inline]
    pub(crate) fn unwritten_byte(&self, at: usize, len: usize) -> Option<u32> {
        let area = self.area.as_ref()?;
        (at..at + len)
            .find(|at| area.written[at / 64] >> (at % 64) & 1 == 0)
            .map(|at| at as u32)
    }

    /// Records that a landing or a store wrote the byte at `at`.
    #[inline]
    pub(crate) fn note_written_byte(&mut self, at: usize) {
        if let Some(area) = &mut self.area {
            area.mark_written(at);
        }
    }

    /// Records that a store instruction or a getllar wrote the quadword at
    /// `at`.
    #[inline]
    pub(crate) fn note_stored_quadword(&mut self, at: usize) {
        if let Some(area) = &mut self.area {
            (at..at + QUADWORD).for_each(|at| area.mark_written(at));
            area.stored[at / QUADWORD / 64] |= 1 << (at / QUADWORD % 64);
        }
    }

    /// Records that the MFC translated a command. The command left the
    /// effective address `ea` in `MFC_DAR`, and changed the bytes
    /// `entry_writes` of the page table.
    pub(crate) fn note_mfc_translation(&mut self, ea: u64, entry_writes: Vec<(ByteRange, u8)>) {
        if let Some(area) = &mut self.area {
            area.mfc.address = Some(ea);
            area.mfc.entry_writes.extend(entry_writes);
        }
    }

    /// Takes the address of the last recorded translation.
    pub(crate) fn take_mfc_address(&mut self) -> Option<u64> {
        self.area.as_mut()?.mfc.address.take()
    }

    /// Takes the bytes of the page table that the translations changed.
    #[inline]
    pub(crate) fn take_entry_writes(&mut self) -> Vec<(ByteRange, u8)> {
        let area = self.area.as_mut();
        area.map_or_else(Vec::new, |area| core::mem::take(&mut area.mfc.entry_writes))
    }

    /// Records the first byte that nothing wrote of the `len` bytes of an
    /// MFC list at `lsa`.
    pub(crate) fn note_list_read(&mut self, lsa: u32, len: u32) {
        if self.area.is_none() {
            return;
        }
        let mut bytes = (0..len).map(|i| self.ls_wrap(lsa.wrapping_add(i)) as usize);
        let byte = bytes.find_map(|at| self.unwritten_byte(at, 1));
        if let Some(area) = &mut self.area {
            area.mfc.unsourced_read = area.mfc.unsourced_read.or(byte);
        }
    }

    /// Takes the byte that [`Self::note_list_read`] recorded.
    pub(crate) fn take_unsourced_read(&mut self) -> Option<u32> {
        self.area.as_mut()?.mfc.unsourced_read.take()
    }

    /// Records the effective address of the transfer that the MFC queues
    /// next.
    pub(crate) fn note_transfer_address(&mut self, ea: u64) {
        if let Some(area) = &mut self.area {
            area.mfc.untranslated.push(ea);
        }
    }

    /// Takes the addresses that [`Self::note_transfer_address`] recorded.
    pub(crate) fn take_transfer_addresses(&mut self) -> Vec<u64> {
        let area = self.area.as_mut();
        area.map_or_else(Vec::new, |area| core::mem::take(&mut area.mfc.untranslated))
    }

    /// Drops what the MFC commands of the step recorded.
    pub(crate) fn drop_mfc_record(&mut self) {
        if let Some(area) = &mut self.area {
            area.mfc = MfcRecord::default();
        }
    }

    /// Takes the ranges that the SPU's instructions wrote since the last
    /// call, as address and length, in ascending order. No two ranges touch.
    pub(crate) fn drain_stored_quadwords(&mut self) -> Vec<(u32, u32)> {
        let mut ranges: Vec<(u32, u32)> = Vec::new();
        let Some(area) = &mut self.area else {
            return ranges;
        };
        for (index, bits) in (0u32..).zip(&mut area.stored) {
            let mut left = core::mem::take(bits);
            while left != 0 {
                let at = (index * 64 + left.trailing_zeros()) * QUADWORD as u32;
                left &= left - 1;
                match ranges.last_mut() {
                    Some((start, len)) if *start + *len == at => *len += QUADWORD as u32,
                    _ => ranges.push((at, QUADWORD as u32)),
                }
            }
        }
        ranges
    }

    /// Whether `MFC_CNTL[Dh]` halts the decrementer.
    pub(crate) fn decrementer_halted(&self) -> bool {
        self.area.as_ref().is_some_and(|a| a.decrementer_halted)
    }

    /// Follows a store of `MFC_CNTL[Dh]` at the tick of the last
    /// [`Self::set_clock`]. The count stops at a later look if there was one.
    ///
    /// [CBEA p:227 s:15.10] After Dh is reset, the decrementer stays halted until a write to SPU_WrDec.
    ///
    /// CellGov chose that the store halts the decrementer with no delay.
    pub(crate) fn set_decrementer_halt(&mut self, halted: bool) {
        let Some(area) = &mut self.area else {
            return;
        };
        area.decrementer_halted = halted;
        let now = self.time_base();
        if halted && self.channels.decrementer.halt(now) {
            self.raise_events(cellgov_ps3_abi::hw::spu::event::TM);
        }
    }
}

#[cfg(test)]
#[path = "tests/area_tests.rs"]
mod tests;
