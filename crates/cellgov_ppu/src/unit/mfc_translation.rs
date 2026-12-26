//! The translation of an SPE's MFC addresses with the PPE's search of the
//! segment lookaside buffer and the hashed page table.
//!
//! [CBEA p:193 s:14] An SPE translates the address of an MFC command as a PPE translates an address, and differs only in the least number of SLB entries.

use cellgov_exec::{MfcAccess, MfcPage, MfcTranslationError, MfcTranslationRegisters};
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory};
use cellgov_ps3_abi::hw::ppu_mmu::PPE_RM_LIMIT_MAX;
use cellgov_ps3_abi::hw::ppu_supervisor::{MSR_DR, MSR_PR};

use super::translation::search_table;
use crate::exec::{PpuFault, PpuInterrupt};
use crate::mmu::{Access, Partition};
use crate::supervisor::{SlbEntry, SupervisorState};

/// The page that translates `ea` for `access` of an MFC with `registers`,
/// from the page table in `memory`. The function is a
/// [`cellgov_exec::MfcTranslator`].
///
/// The search uses a PPE thread's registers that hold the MFC's values:
/// the SLB entries, the page table, the page sizes and the problem state.
/// When two valid entries hold the same segment, the search takes the one
/// with the lower index.
///
/// # Errors
///
/// Returns one of these:
/// - the fault of the access;
/// - [`MfcTranslationError::Unmodelled`] when the registers name no page
///   table or a reserved page size, or when the memory gives no bytes of a
///   group that the search reads.
pub fn translate_mfc_address(
    registers: &MfcTranslationRegisters,
    memory: &GuestMemory,
    ea: u64,
    access: MfcAccess,
) -> Result<MfcPage, MfcTranslationError> {
    let unmodelled = |what| MfcTranslationError::Unmodelled { ea, what };
    let mut sup = SupervisorState::new(if registers.problem_state {
        MSR_DR | MSR_PR
    } else {
        MSR_DR
    });
    sup.partition = Partition::new(registers.sdr, PPE_RM_LIMIT_MAX, 0, registers.page_sizes)
        .map_err(|_| unmodelled("the MFC registers name no page table or a reserved page size"))?;
    for (slot, entry) in sup.slb.iter_mut().zip(registers.slb) {
        *slot = SlbEntry {
            esid_v: entry.esid,
            vsid_flags: entry.vsid,
        };
    }
    let kind = match access {
        MfcAccess::Get => Access::Load,
        MfcAccess::Put => Access::Store,
    };
    let search = search_table(&sup, memory, &[], ea, kind)
        .map_err(|_| unmodelled("the memory does not give the bytes of the page table"))?;
    let page = search.result.map_err(|fault| match fault {
        PpuFault::Interrupt(PpuInterrupt::DataSegment { .. }) => {
            MfcTranslationError::Segment { ea }
        }
        PpuFault::Interrupt(PpuInterrupt::DataStorage {
            protection: true, ..
        }) => MfcTranslationError::Protection { ea },
        PpuFault::Interrupt(PpuInterrupt::DataStorage { .. }) => {
            MfcTranslationError::NotFound { ea }
        }
        _ => unmodelled("the table search gives no fault of an MFC access"),
    })?;
    let change = (access == MfcAccess::Put)
        .then_some(search.entry)
        .flatten()
        .and_then(|entry| entry.change_write());
    let entry_writes = search
        .entry
        .and_then(|entry| entry.reference_write())
        .into_iter()
        .chain(change)
        .map(|(at, byte)| {
            // A search finds no entry at the end of the address space.
            ByteRange::new(GuestAddr::new(at), 1)
                .map(|range| (range, byte))
                .ok_or_else(|| unmodelled("a page table entry ends the address space"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(MfcPage {
        ea: page.ea,
        ra: page.ra,
        len: page.len,
        entry_writes,
    })
}

#[cfg(test)]
#[path = "tests/mfc_translation_tests.rs"]
mod tests;
