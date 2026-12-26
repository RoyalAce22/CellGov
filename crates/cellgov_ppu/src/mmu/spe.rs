//! The translation of the addresses of an SPE that lv1 runs, with the PPE's
//! search of the segment lookaside buffer (SLB) and the hashed page table.
//!
//! [CBEA p:193 s:14] An SPE translates the address of an MFC command as a PPE translates an address, and differs only in the least number of SLB entries.

use std::cell::Cell;

use cellgov_mem::{ByteRange, GuestAddr, GuestMemory};
use cellgov_ps3_abi::hw::ppu_mmu::{PPE_RM_LIMIT_MAX, PTE_BYTES, SEGMENT_LOG2};
use cellgov_ps3_abi::hw::ppu_supervisor::{MSR_DR, SLB_VALID};

use super::{translate_entry, Access, Partition, PtegHalf, Translation, PTEG_HALF_BYTES};
use crate::exec::{PpuFault, PpuInterrupt};
use crate::supervisor::{SlbEntry, SupervisorState};

/// Each byte of a page table entry that an access changes: its real address
/// and its new value.
type EntryWrites = Vec<(u64, u8)>;

/// Why [`translate_spe_address`] gives no page for an address.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("no translation for {what}")]
pub struct SpeAddressError {
    /// The case, as the refusal of the access names it.
    pub what: &'static str,
}

impl SpeAddressError {
    const fn new(what: &'static str) -> Self {
        Self { what }
    }
}

/// One half of the page table entry group at the real address `addr` of
/// `memory`, or `None` when the memory gives no value for a byte.
fn pteg_half(memory: &GuestMemory, addr: u64, half: PtegHalf) -> Option<[u8; PTEG_HALF_BYTES]> {
    let mut entries = [0; PTEG_HALF_BYTES];
    let slots = entries.as_chunks_mut::<PTE_BYTES>().0.iter_mut();
    for (out, slot) in slots.zip(half.slots()) {
        let start = addr.checked_add((slot * PTE_BYTES) as u64)?;
        let range = ByteRange::new(GuestAddr::new(start), PTE_BYTES as u64)?;
        out.copy_from_slice(&memory.read(range)?);
    }
    Some(entries)
}

/// The page that translates the effective address `ea` for a privileged
/// data access of an SPE, and each byte of its page table entry that the
/// access changes: the byte's real address and its new value.
///
/// [CBE-Handbook p:108 s:4.3.5.2] The hardware table lookup of an SPE updates R and C in the page table entry.
///
/// `slb` holds the ESID and the VSID doubleword of each entry. `sdr` and
/// `page_sizes` have the form of a PPE's SDR1 and HID6\[LB\]. The access is a
/// write when `write` is set.
///
/// # Errors
///
/// Returns the reason in these cases:
/// - the registers name no page table or a reserved page size;
/// - two different valid entries of the SLB hold the segment;
/// - no entry of the SLB or of the page table holds the page, or the page
///   does not permit the access, for which the console raises an interrupt;
/// - `memory` gives no value for a byte that the search reads.
pub fn translate_spe_address(
    slb: &[(u64, u64)],
    sdr: u64,
    page_sizes: u8,
    memory: &GuestMemory,
    ea: u64,
    write: bool,
) -> Result<(Translation, EntryWrites), SpeAddressError> {
    let mut sup = SupervisorState::new(MSR_DR);
    sup.partition = Partition::new(sdr, PPE_RM_LIMIT_MAX, 0, page_sizes).map_err(|_| {
        SpeAddressError::new("an SPE whose registers name no page table or a reserved page size")
    })?;
    for (slot, &(esid_v, vsid_flags)) in sup.slb.iter_mut().zip(slb) {
        *slot = SlbEntry { esid_v, vsid_flags };
    }
    // [CBE-Handbook p:105 s:4.3.3.3] The SLB does not detect several entries that match, and the result is unpredictable.
    let mut held = slb
        .iter()
        .filter(|(esid, _)| esid & SLB_VALID != 0 && esid >> SEGMENT_LOG2 == ea >> SEGMENT_LOG2)
        .map(|&(_, vsid)| vsid);
    let first = held.next();
    if held.any(|vsid| Some(vsid) != first) {
        return Err(SpeAddressError::new(
            "an SPE with two different SLB entries for one segment",
        ));
    }
    let access = if write { Access::Store } else { Access::Load };
    let unread = Cell::new(false);
    let (page, entry) = translate_entry(ea, access, &sup, |addr, half| {
        let entries = pteg_half(memory, addr, half);
        unread.set(unread.get() || entries.is_none());
        entries
    });
    if unread.get() {
        return Err(SpeAddressError::new(
            "an SPE page table search of bytes that the memory does not give",
        ));
    }
    let page = page.map_err(|fault| {
        SpeAddressError::new(match fault {
            PpuFault::Interrupt(PpuInterrupt::DataSegment { .. }) => {
                "an SPE access in a segment that no SLB entry holds"
            }
            PpuFault::Interrupt(PpuInterrupt::DataStorage {
                protection: true, ..
            }) => "an SPE access that its page does not permit",
            _ => "an SPE access to a page that no page table entry holds",
        })
    })?;
    let changes = entry.map(|entry| {
        let change = write.then(|| entry.change_write()).flatten();
        [entry.reference_write(), change]
    });
    Ok((page, changes.into_iter().flatten().flatten().collect()))
}

#[cfg(test)]
#[path = "tests/spe_tests.rs"]
mod tests;
