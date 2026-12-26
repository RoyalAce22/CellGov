//! What an SPU behind the area of a physical SPU records beside its
//! architectural state.
//!
//! lv1's reset does not give the bytes of the local store. So the SPU
//! records which bytes something wrote, and stops before it uses another
//! byte. The runtime shows the SPU's own stores to the kernel, so the SPU
//! also records which quadwords its store instructions wrote.
//!
//! The registers, the FPSCR and SRR0 have no such record. No source gives
//! what lv1's reset leaves in them, and CellGov starts them at 0, as
//! [`SpuState::new`] does. The count of the decrementer has no record
//! either. No source gives it before the first write to `SPU_WrDec`, and
//! CellGov starts it at `u32::MAX`.

use super::SpuState;

/// The bytes that one store instruction writes.
const QUADWORD: usize = 16;

/// The record of an SPU behind an area.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AreaRecord {
    /// One bit for each byte of the local store that something wrote.
    written: Vec<u64>,
    /// One bit for each quadword that the SPU's stores wrote after the
    /// last [`SpuState::drain_stored_quadwords`].
    stored: Vec<u64>,
    /// `MFC_CNTL[Dh]` halts the decrementer.
    decrementer_halted: bool,
}

impl AreaRecord {
    /// The record of an SPU whose local store has `ls_len` bytes.
    fn new(ls_len: usize) -> Self {
        Self {
            written: vec![0; ls_len.div_ceil(64)],
            stored: vec![0; ls_len.div_ceil(QUADWORD * 64)],
            decrementer_halted: false,
        }
    }

    fn mark_written(&mut self, at: usize) {
        self.written[at / 64] |= 1 << (at % 64);
    }
}

impl SpuState {
    /// Puts the SPU behind an area. No byte of the local store counts as
    /// written after the call.
    pub(crate) fn enter_area(&mut self) {
        self.area = Some(Box::new(AreaRecord::new(self.ls.len())));
    }

    /// Whether the SPU is behind an area.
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

    /// Records that a store instruction wrote the quadword at `at`.
    #[inline]
    pub(crate) fn note_stored_quadword(&mut self, at: usize) {
        if let Some(area) = &mut self.area {
            (at..at + QUADWORD).for_each(|at| area.mark_written(at));
            area.stored[at / QUADWORD / 64] |= 1 << (at / QUADWORD % 64);
        }
    }

    /// Takes the ranges that store instructions wrote since the last call,
    /// as address and length, in ascending order. No two ranges touch.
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

    /// Follows a store of `MFC_CNTL[Dh]` at the SPU's clock.
    ///
    /// The end of the halt does not start the decrementer again.
    /// [CBEA p:227 s:15.10] After Dh is reset, the decrementer stays halted until a write to SPU_WrDec.
    ///
    /// CellGov chose that the store halts the decrementer with no delay.
    pub(crate) fn set_decrementer_halt(&mut self, halted: bool) {
        let Some(area) = &mut self.area else {
            return;
        };
        area.decrementer_halted = halted;
        let now = self.time_base();
        if halted && self.channels.decrementer.stop(now) {
            self.raise_events(cellgov_ps3_abi::hw::spu::event::TM);
        }
    }
}

#[cfg(test)]
#[path = "tests/area_tests.rs"]
mod tests;
