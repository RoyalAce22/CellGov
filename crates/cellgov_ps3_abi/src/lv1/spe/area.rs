//! The physical SPUs that lv1 gives the logical SPEs, and the real
//! address of each one's area.
//!
//! The chip has [`CHIP_SPES`] SPEs. lv1 gives an index only to an SPE that
//! its boot parameters do not mark faulty. The index follows
//! [`PHYSICAL_SPU_ORDER`], so index n is not SPE n of the chip.
//!
//! Facts: `topic:lv1.spe.physical_spu_order`.

use super::LOGICAL_SPE_AREA_SIZE;
use crate::lv1::status::{zero_extended, LV1_ACCESS_VIOLATION};

/// The number of SPEs on the chip.
///
/// [CBE-Handbook p:122 s:5.1]
pub const CHIP_SPES: u64 = 8;

/// The order in which lv1 gives the chip's SPEs their physical SPU
/// indices [OFW-4.93 lv1 a:0x329AF8-0x329B14].
///
/// The order is a ring; see [`BootSpes::chip_spe`] for its start.
pub const PHYSICAL_SPU_ORDER: [u64; CHIP_SPES as usize] = [0, 2, 4, 6, 7, 5, 3, 1];

/// The boot parameters of one firmware's lv1 that decide the physical
/// SPUs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BootSpes {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The real address of the chip's MMIO, `be.0.bp_base`.
    pub mmio_base: u64,
    /// The fault bitmaps, `be.0.spu.faultbm`. In each bitmap, bit
    /// 0x80 >> n is SPE n of the chip:
    /// - the low word marks each SPE that the partitions cannot use;
    /// - the high word marks each SPE that lv1 does not keep for itself.
    pub fault_bitmaps: u64,
}

/// The console capture of the words that give each physical SPU index its
/// SPE of the chip.
///
/// The value is the capture's ID in the microtest suite. Its README gives the
/// method and the lv1 addresses.
pub const PHYSICAL_SPU_CAPTURE: &str = "lv1_spe_physical_order";

/// The boot parameters of the reference console, for each firmware whose
/// lv1 image shows the rule of [`BootSpes::chip_spe`], ascending.
///
/// The console's chip has one faulty SPE, SPE 3, and lv1 keeps SPE 4 for
/// itself. Another console can have another faulty SPE. The capture
/// [`PHYSICAL_SPU_CAPTURE`] gives the values.
pub const BOOT_SPES: &[BootSpes] = &[BootSpes {
    firmware: "4.93",
    mmio_base: 0x200_0000_0000,
    fault_bitmaps: 0x0000_00F7_0000_0018,
}];

impl BootSpes {
    /// Whether lv1 keeps SPE `spe` of the chip for itself.
    fn kept(&self, spe: u64) -> bool {
        !(self.fault_bitmaps >> 32) & (0x80 >> spe) != 0
    }

    /// Whether lv1 gives SPE `spe` of the chip an index.
    fn indexed(&self, spe: u64) -> bool {
        !self.fault_bitmaps & (0x80 >> spe) != 0 || self.kept(spe)
    }

    /// The chip's SPE with the physical SPU index `index`, or `None` when
    /// lv1 gives no SPE that index.
    ///
    /// lv1 starts in [`PHYSICAL_SPU_ORDER`] after the first SPE that it
    /// keeps, or at the start when it keeps none. It gives the next index
    /// to each SPE that the bitmaps let it use, and wraps at the end.
    pub fn chip_spe(&self, index: u64) -> Option<u64> {
        let start = PHYSICAL_SPU_ORDER
            .iter()
            .position(|&spe| self.kept(spe))
            .map_or(0, |at| at + 1);
        PHYSICAL_SPU_ORDER
            .iter()
            .cycle()
            .skip(start)
            .take(PHYSICAL_SPU_ORDER.len())
            .copied()
            .filter(|&spe| self.indexed(spe))
            .nth(usize::try_from(index).ok()?)
    }

    /// The real address of the area of the physical SPU `index`, or `None`
    /// when lv1 gives no SPE that index.
    ///
    /// The area has the layout and size of a logical SPE's area; see
    /// [`LOGICAL_SPE_AREA_SIZE`].
    ///
    /// [CBE-Handbook p:122 s:5.1] The local store, problem state and
    /// privilege 2 areas of SPE n start at BE_MMIO_Base + n * 0x80000.
    pub fn area(&self, index: u64) -> Option<u64> {
        Some(self.mmio_base + self.chip_spe(index)? * LOGICAL_SPE_AREA_SIZE)
    }
}

/// The boot parameters at the firmware version `firmware`, or `None` when
/// no source gives them.
pub fn boot_spes(firmware: &str) -> Option<&'static BootSpes> {
    BOOT_SPES.iter().find(|spes| spes.firmware == firmware)
}

/// The largest page shift with which `write_htab_entry` maps a page of an
/// enabled SPE's area [OFW-4.93 lv1 a:0x2FF1A8-0x2FF1B8].
pub const LOGICAL_SPE_AREA_PAGE_SHIFT_MAX: u32 = 16;

/// The r3 of `write_htab_entry` for a valid entry whose page lies in the
/// area of an SPE that holds no physical SPU: `LV1_ACCESS_VIOLATION` (-5),
/// zero-extended [OFW-4.93 lv1 a:0x2ED5E0-0x2ED604].
///
/// This check comes before the check of the page size.
///
/// Facts: `topic:lv1.spe.translation_of_an_spe_area`.
pub const WRITE_HTAB_IDLE_SPE_AREA_R3: u64 = zero_extended(LV1_ACCESS_VIOLATION);

/// The r3 of `write_htab_entry` for a valid entry whose page lies in the
/// area of an enabled SPE and has a shift above
/// [`LOGICAL_SPE_AREA_PAGE_SHIFT_MAX`]: `LV1_ACCESS_VIOLATION` (-5), with
/// r6 marked [OFW-4.93 lv1 a:0x2ED60C-0x2ED618].
///
/// Facts: `topic:lv1.spe.translation_of_an_spe_area`.
pub const WRITE_HTAB_SPE_AREA_PAGE_SIZE_R3: u64 = 0x0000_0008_FFFF_FFFB;

#[cfg(test)]
#[path = "../tests/spe/spe_area_tests.rs"]
mod tests;
