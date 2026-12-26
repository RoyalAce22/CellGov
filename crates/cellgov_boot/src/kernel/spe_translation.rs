//! Gives the hypervisor the PPU model's page table search for the memory
//! accesses of a type 1 SPE.
//!
//! The hypervisor does not depend on the PPU model, so the kernel run joins
//! the two. The search is that of the MFC of a type 0 SPE,
//! [`translate_mfc_address`].

use cellgov_exec::{MfcAccess, MfcSlbEntry, MfcTranslationError, MfcTranslationRegisters};
use cellgov_lv1::{SpePage, SpePageError, SpeTables};
use cellgov_mem::GuestMemory;
use cellgov_ppu::translate_mfc_address;
use cellgov_ps3_abi::hw::ppu_mmu::SEGMENT_LOG2;

/// The page that translates `ea` for a privileged access of an SPE with
/// `tables`. The function is a [`cellgov_lv1::SpeTranslator`].
///
/// # Errors
///
/// Returns the reason in these cases:
/// - two different valid entries of the SLB hold the segment of `ea`;
/// - [`translate_mfc_address`] gives no page. For a fault, the console
///   raises an interrupt.
pub(super) fn translate(
    tables: &SpeTables,
    memory: &GuestMemory,
    ea: u64,
    write: bool,
) -> Result<SpePage, SpePageError> {
    let slb = tables.slb.map(|(esid, vsid)| MfcSlbEntry { esid, vsid });
    // [CBE-Handbook p:105 s:4.3.3.3] The SLB does not detect several entries that match, and the result is unpredictable.
    let mut held = slb
        .iter()
        .filter(|entry| entry.valid() && entry.esid >> SEGMENT_LOG2 == ea >> SEGMENT_LOG2)
        .map(|entry| entry.vsid);
    let first = held.next();
    if held.any(|vsid| Some(vsid) != first) {
        let what = "an SPE with two different SLB entries for one segment";
        return Err(SpePageError { what });
    }
    let registers = MfcTranslationRegisters {
        slb,
        sdr: tables.sdr,
        page_sizes: tables.page_sizes,
        problem_state: false,
    };
    let access = if write {
        MfcAccess::Put
    } else {
        MfcAccess::Get
    };
    let page = translate_mfc_address(&registers, memory, ea, access).map_err(|error| {
        let what = match error {
            MfcTranslationError::Segment { .. } => {
                "an SPE access in a segment that no SLB entry holds"
            }
            MfcTranslationError::NotFound { .. } => {
                "an SPE access to a page that no page table entry holds"
            }
            MfcTranslationError::Protection { .. } => "an SPE access that its page does not permit",
            MfcTranslationError::Unmodelled { what, .. } => what,
        };
        SpePageError { what }
    })?;
    let entry_writes = page.entry_writes.into_iter();
    Ok(SpePage {
        ea: page.ea,
        ra: page.ra,
        len: page.len,
        entry_writes: entry_writes
            .map(|(range, byte)| (range.start().raw(), byte))
            .collect(),
    })
}

#[cfg(test)]
#[path = "tests/spe_translation_tests.rs"]
mod tests;
