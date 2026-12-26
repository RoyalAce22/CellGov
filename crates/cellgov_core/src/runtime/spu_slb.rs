//! The segment lookaside buffer (SLB) of a physical SPU, and the
//! translation of its MFC's effective addresses.
//!
//! Each physical SPU has one SLB, which its area holds. The kernel writes
//! it through the privilege 2 registers of the area. Only a type 0 SPE gives
//! the kernel an area, and hypercall 62 refuses a type 0 SPE.
//!
//! The model holds no translation lookaside buffer: each translation
//! searches the page table.
//!
//! CellGov chose to charge no guest time for a store to an SLB register or
//! for a search of the page table. No source gives these times.
//!
//! Facts: `topic:hw.spu.area_slb`, `topic:hw.spu.area_enable`,
//! `hw.spu.area_reset.slb`, `hw.spu.area_reset.slb_caller`,
//! `lv1.spe.set_slb_type_0_check`.

use cellgov_exec::{MfcAccess, MfcPage, MfcSlbEntry, MfcTranslationError, MfcTranslationRegisters};
use cellgov_lv1::Hypervisor;
use cellgov_mem::GuestMemory;
use cellgov_ps3_abi::hw::ppu_supervisor::{SLB_ESID, SLB_VALID};
use cellgov_ps3_abi::hw::spu_slb::{
    MFC_SLB_ENTRIES, MFC_SLB_ESID_BITS, MFC_SLB_INDEX_RESET, MFC_SLB_VSID_BITS, MFC_SR1_ENABLED,
    MFC_SR1_PR, MFC_SR1_R, SLB_INVALIDATE_CLASS, SLB_VSID_CLASS,
};
use cellgov_ps3_abi::lv1::page_table::{select_hid6_lb, select_sdr1};

use super::spu_area::{SpuArea, SpuAreaRefusal, SpuAreas};
use super::Runtime;

const _: () = assert!(
    MFC_SR1_ENABLED & MFC_SR1_R != 0,
    "the MFC of an enabled SPE translates its addresses"
);

/// A register of the privilege 2 area that manages the SLB.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SlbRegister {
    Index,
    Esid,
    Vsid,
    InvalidateEntry,
    InvalidateAll,
}

impl SlbRegister {
    /// The bits of the register that the model takes in a store.
    ///
    /// [CBE-Handbook p:106 s:4.3.3.4] A store to SLB_Invalidate_All retains no data.
    pub(super) fn store_bits(self) -> u64 {
        match self {
            Self::Index => MFC_SLB_ENTRIES as u64 - 1,
            Self::Esid => MFC_SLB_ESID_BITS,
            Self::Vsid => MFC_SLB_VSID_BITS,
            Self::InvalidateEntry => SLB_ESID | SLB_INVALIDATE_CLASS,
            Self::InvalidateAll => u64::MAX,
        }
    }
}

/// The SLB of a physical SPU, with the entry that `SLB_Index` selects.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct MfcSlb {
    pub(super) index: u8,
    pub(super) entries: [MfcSlbEntry; MFC_SLB_ENTRIES],
}

impl Default for MfcSlb {
    /// The state after lv1's reset, which the enable of an SPE repeats.
    fn default() -> Self {
        Self {
            index: MFC_SLB_INDEX_RESET,
            entries: [MfcSlbEntry::default(); MFC_SLB_ENTRIES],
        }
    }
}

impl MfcSlb {
    /// The valid entries of the segment of `ea`.
    fn segment(&self, ea: u64) -> impl Iterator<Item = &MfcSlbEntry> {
        self.entries
            .iter()
            .filter(move |entry| entry.valid() && (entry.esid ^ ea) & SLB_ESID == 0)
    }

    /// The word that a load of `register` gives, or `None` for `SLB_Index`,
    /// whose loads no source gives.
    ///
    /// [CBE-Handbook p:105 s:4.3.3.2] A load of SLB_ESID or SLB_VSID gives the word of the entry that SLB_Index selects.
    /// [CBE-Handbook p:106 s:4.3.3.4] A load of either invalidate register gives 0.
    pub(super) fn load(&self, register: SlbRegister) -> Option<u64> {
        let entry = self.entries.get(usize::from(self.index))?;
        match register {
            SlbRegister::Index => None,
            SlbRegister::Esid => Some(entry.esid),
            SlbRegister::Vsid => Some(entry.vsid),
            SlbRegister::InvalidateEntry | SlbRegister::InvalidateAll => Some(0),
        }
    }

    /// Whether the model takes a store of `value` to `register`, apart from
    /// the bits of [`SlbRegister::store_bits`].
    ///
    /// The model refuses an invalidate that names the segment of a valid
    /// entry and the other class, because two documents disagree on it:
    /// [CBEA p:199 s:14.2.5] The class is an additional qualifier for the ESID.
    /// [CBE-Handbook p:103 s:4.3.3] The memory management unit stores the class and does not use it.
    pub(super) fn check_store(
        &self,
        register: SlbRegister,
        value: u64,
    ) -> Result<(), SpuAreaRefusal> {
        let other_class = |entry: &MfcSlbEntry| {
            (entry.vsid & SLB_VSID_CLASS != 0) != (value & SLB_INVALIDATE_CLASS != 0)
        };
        if register == SlbRegister::InvalidateEntry && self.segment(value).any(other_class) {
            return Err(SpuAreaRefusal::SlbClass);
        }
        Ok(())
    }

    /// Lands the checked store of `value` to `register`.
    ///
    /// [CBE-Handbook p:106 s:4.3.3.4] An invalidate clears V of the entry and leaves its other bits.
    pub(super) fn store(&mut self, register: SlbRegister, value: u64) {
        let selected = self.entries.get_mut(usize::from(self.index));
        match register {
            SlbRegister::Index => self.index = value as u8,
            SlbRegister::Esid => selected.into_iter().for_each(|entry| entry.esid = value),
            SlbRegister::Vsid => selected.into_iter().for_each(|entry| entry.vsid = value),
            SlbRegister::InvalidateEntry => {
                self.invalidate(|esid| (esid ^ value) & SLB_ESID == 0);
            }
            SlbRegister::InvalidateAll => self.invalidate(|_| true),
        }
    }

    /// Clears V of each entry whose `SLB_ESID` word `named` takes.
    fn invalidate(&mut self, named: impl Fn(u64) -> bool) {
        for entry in &mut self.entries {
            if named(entry.esid) {
                entry.esid &= !SLB_VALID;
            }
        }
    }
}

impl Runtime {
    /// The page that translates the effective address `ea` for `access` of
    /// the MFC of physical SPU `spu`.
    ///
    /// The search uses the SLB of the SPU, and the page table and the page
    /// sizes of the address space that the SPE's construct named. It
    /// changes nothing: [`MfcPage::entry_writes`] holds the bytes of the
    /// page table entry that the access changes.
    ///
    /// # Errors
    ///
    /// Returns the fault of the access, or
    /// [`MfcTranslationError::Unmodelled`] in one of these cases:
    /// - the SPU has no area;
    /// - no SPE that lv1 enabled holds the SPU;
    /// - lv1 took the SPU back from an earlier SPE;
    /// - the runtime holds no page table for the SPE's address space;
    /// - that address space does not name two large page sizes;
    /// - two valid entries hold the segment.
    pub fn translate_spu_mfc_address(
        &self,
        spu: u64,
        ea: u64,
        access: MfcAccess,
    ) -> Result<MfcPage, MfcTranslationError> {
        self.spu_storage_view().translate(spu, ea, access)
    }

    /// The parts of the runtime that translate for the physical SPUs.
    pub(super) fn spu_storage_view(&self) -> SpuStorageView<'_> {
        SpuStorageView {
            areas: &self.spu_areas,
            hypervisor: &self.hypervisor,
            memory: &self.memory,
        }
    }
}

/// The parts of the runtime that translate the addresses of the MFCs of the
/// physical SPUs.
#[derive(Clone, Copy)]
pub(super) struct SpuStorageView<'a> {
    pub(super) areas: &'a SpuAreas,
    pub(super) hypervisor: &'a Hypervisor,
    pub(super) memory: &'a GuestMemory,
}

impl SpuStorageView<'_> {
    /// See [`Runtime::translate_spu_mfc_address`].
    pub(super) fn translate(
        &self,
        spu: u64,
        ea: u64,
        access: MfcAccess,
    ) -> Result<MfcPage, MfcTranslationError> {
        let unmodelled = |what| MfcTranslationError::Unmodelled { ea, what };
        let area = self
            .areas
            .0
            .get(&spu)
            .ok_or_else(|| unmodelled("the SPU has no area"))?;
        // The enable of a later SPE clears the SLB [OFW-4.93 lv1 a:0x2FC36C],
        // and the area still holds the entries of the earlier SPE.
        if area.released {
            return Err(unmodelled("lv1 took the SPU back and reset it"));
        }
        // [CBE-Handbook p:105 s:4.3.3.3] The SLB does not detect several entries that match, and the result is unpredictable.
        if area.slb.segment(ea).count() > 1 {
            return Err(unmodelled("two valid SLB entries hold the segment"));
        }
        let registers = self
            .spu_mfc_translation_registers(spu, area)
            .map_err(unmodelled)?;
        (area.translate)(&registers, self.memory, ea, access)
    }

    /// The registers with which the MFC of `spu` translates, as lv1 set
    /// them when it enabled the SPE.
    ///
    /// # Errors
    ///
    /// Returns the reason why the runtime does not hold them.
    fn spu_mfc_translation_registers(
        &self,
        spu: u64,
        area: &SpuArea,
    ) -> Result<MfcTranslationRegisters, &'static str> {
        let groups = self.hypervisor.groups();
        let spes = groups.spe();
        let vas_id = spes
            .enabled()
            .enabled()
            .values()
            .find(|enabled| enabled.spu == spu)
            .and_then(|enabled| spes.spes().spe(enabled.spe))
            .ok_or("no enabled SPE holds the SPU")?
            .vas_id;
        let spaces = groups.memory().spaces();
        let (space, table) = spaces
            .space(vas_id)
            .zip(spaces.table_real(vas_id))
            .ok_or("the hypervisor holds no page table for the SPE's address space")?;
        // For a page size that the address space does not name, lv1 selects
        // the reserved size.
        // Facts: `hw.spu.area_enable.page_sizes`.
        if space.page_size_count < 2 {
            return Err("the SPE's address space does not name two large page sizes");
        }
        Ok(MfcTranslationRegisters {
            slb: area.slb.entries,
            sdr: select_sdr1(table, space.htab_size_exp),
            page_sizes: select_hid6_lb(space.page_size_count, space.page_shifts),
            problem_state: MFC_SR1_ENABLED & MFC_SR1_PR != 0,
        })
    }
}

#[cfg(test)]
#[path = "tests/spu_slb_tests.rs"]
mod tests;
