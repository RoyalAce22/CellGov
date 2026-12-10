//! The translation fault a main-storage transfer raises.

use cellgov_mem::{ByteRange, GuestMemory, MemError};
use cellgov_ps3_abi::hw::ppu::CELL_EA_LIMIT;
use cellgov_ps3_abi::hw::ppu_mmu::SEGMENT_LOG2;

use crate::{DmaCompletion, MfcCommandError};

/// Return the fault the main-storage ranges of `c` raise, or `None`.
///
/// The guard checks the read range before the write range, each with
/// [`range_fault`].
#[inline]
pub fn translation_fault(
    memory: &GuestMemory,
    c: &DmaCompletion,
    payloaded: bool,
) -> Option<MfcCommandError> {
    let request = c.request();
    request
        .main_storage_read(payloaded)
        .and_then(|range| range_fault(memory, range, false))
        .or_else(|| {
            request
                .main_storage_write()
                .and_then(|range| range_fault(memory, range, true))
        })
}

/// Return the fault an MFC access to `range` of `memory` raises, or
/// `None`. The access writes the range when `write` is set.
///
/// The rule does not depend on the command: a get, a put and a getllar
/// fault alike. A non-empty range faults when:
///
/// - it runs past the effective-address space (a data-segment fault);
/// - an MFC-unmapped span of `memory` holds a byte of it (a data-segment
///   fault);
/// - `memory` has no region for a byte of it. The fault is a data-storage
///   fault at that byte when the byte's effective segment holds a region
///   byte that the MFC translates, and a data-segment fault otherwise;
/// - `memory` has a region for it that the access may not use (a
///   data-storage fault).
///
/// The console captures show these faults:
///
/// - `spu_ea_bound`: a data-segment fault for an access to an effective
///   segment that holds nothing that the MFC translates. This includes
///   0x0F000000, in the segment of the program's text and PPU data, which
///   carry no SPU flag;
/// - `spu_mfc_segment_access`: a data-segment fault for a put or a get on
///   a program segment with no SPU flag, which the PPU can write;
/// - `spu_mfc_segment_edges`: a data-storage fault for a get on a page
///   that nothing maps, in the effective segment of the SPU segments;
/// - `spu_mfc_getllar_unmapped`: a data-storage fault for a getllar on
///   such a page.
///
/// The probe read of the range does not enter the read log.
///
/// [CBEA p:120 s:9.1.7] a segment fault raises the MFC data-segment interrupt; a mapping fault or a protection violation raises the MFC data-storage interrupt.
pub fn range_fault(memory: &GuestMemory, range: ByteRange, write: bool) -> Option<MfcCommandError> {
    if range.length() == 0 {
        return None;
    }
    let ea = range.start().raw();
    // `ByteRange` holds only ranges that fit the 64-bit space.
    let last = ea + (range.length() - 1);
    if last > CELL_EA_LIMIT || memory.mfc_unmapped_byte(ea, range.length()).is_some() {
        return Some(MfcCommandError::DataSegment { ea });
    }
    // A byte that a device owns is storage the machine has; the
    // register files judge a transfer that reaches one.
    let backed = memory.with_reads_unlogged(|mem: &GuestMemory| {
        matches!(
            mem.read_checked(range),
            Ok(_) | Err(MemError::OwnedByDevice { .. })
        )
    });
    if !backed {
        return Some(unbacked_fault(memory, range));
    }
    let permitted = !write
        || memory
            .validate_write(range, range.length() as usize)
            .is_ok();
    (!permitted).then_some(MfcCommandError::DataStorage { ea })
}

/// The fault of `range`, which `memory` does not back in full.
///
/// The fault names the first byte that no region holds. It is a
/// data-storage fault when the effective segment of that byte holds a
/// region byte outside the MFC-unmapped spans. Otherwise it is a
/// data-segment fault at the range's first byte.
fn unbacked_fault(memory: &GuestMemory, range: ByteRange) -> MfcCommandError {
    let ea = range.start().raw();
    match first_unbacked(memory, ea, range.length()) {
        Some(byte) if segment_translated(memory, byte) => MfcCommandError::DataStorage { ea: byte },
        _ => MfcCommandError::DataSegment { ea },
    }
}

/// The first byte of `[ea, ea + len)` that no region of `memory` holds,
/// or `None` when a region holds every byte.
fn first_unbacked(memory: &GuestMemory, ea: u64, len: u64) -> Option<u64> {
    let end = ea.saturating_add(len);
    let mut cursor = ea;
    for region in memory.regions() {
        let region_end = region.base().saturating_add(region.size());
        if region_end <= cursor {
            continue;
        }
        if region.base() > cursor {
            break;
        }
        cursor = region_end;
        if cursor >= end {
            return None;
        }
    }
    Some(cursor)
}

/// Whether the effective segment that holds `addr` holds a region byte of
/// `memory` that no MFC-unmapped span holds.
///
/// CellGov models no segment table. A segment that holds such a byte is
/// one that the MFC translates.
fn segment_translated(memory: &GuestMemory, addr: u64) -> bool {
    let low = addr >> SEGMENT_LOG2 << SEGMENT_LOG2;
    let high = low.saturating_add(1 << SEGMENT_LOG2);
    let spans = memory.mfc_unmapped_spans();
    memory.regions().any(|region| {
        let start = region.base().max(low);
        let end = region.base().saturating_add(region.size()).min(high);
        start < end && !spans.iter().any(|&(s, e)| s <= start && end <= e)
    })
}

#[cfg(test)]
#[path = "tests/translation_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/unbacked_tests.rs"]
mod unbacked_tests;
