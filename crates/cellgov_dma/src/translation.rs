//! The translation fault a main-storage transfer raises.

use cellgov_mem::{ByteRange, GuestMemory, MemError};
use cellgov_ps3_abi::hw::ppu::CELL_EA_LIMIT;

use crate::{DmaCompletion, MfcCommandError};

/// Return the fault the main-storage ranges of `c` raise, or `None`.
///
/// The guard checks the read range before the write range. A range faults
/// when:
///
/// - it runs past the effective-address space, or `memory` has no region
///   for it (a data-segment fault);
/// - an MFC-unmapped span of `memory` holds a byte of it (a data-segment
///   fault);
/// - `memory` has a region for it that the access may not use (a
///   data-storage fault).
///
/// The console captures show these data-segment faults:
///
/// - `spu_ea_bound`: an access to an address that the process maps
///   nothing at;
/// - `spu_mfc_segment_access`: a put or a get on a program segment with
///   no SPU flag, which the PPU can write.
///
/// The probe read of each range does not enter the read log.
///
/// [CBEA p:120 s:9.1.7] a segment fault raises the MFC data-segment interrupt; a mapping fault or a protection violation raises the MFC data-storage interrupt.
#[inline]
pub fn translation_fault(
    memory: &GuestMemory,
    c: &DmaCompletion,
    payloaded: bool,
) -> Option<MfcCommandError> {
    let check = |range: ByteRange, write: bool| {
        if range.length() == 0 {
            return None;
        }
        let ea = range.start().raw();
        // `ByteRange` holds only ranges that fit the 64-bit space.
        let last = ea + (range.length() - 1);
        // A byte that a device owns is storage the machine has; the
        // register files judge a transfer that reaches one.
        let backed = last <= CELL_EA_LIMIT
            && memory.with_reads_unlogged(|mem: &GuestMemory| {
                matches!(
                    mem.read_checked(range),
                    Ok(_) | Err(MemError::OwnedByDevice { .. })
                )
            });
        if !backed || memory.mfc_unmapped_byte(ea, range.length()).is_some() {
            return Some(MfcCommandError::DataSegment { ea });
        }
        let permitted = !write
            || memory
                .validate_write(range, range.length() as usize)
                .is_ok();
        (!permitted).then_some(MfcCommandError::DataStorage { ea })
    };
    let request = c.request();
    request
        .main_storage_read(payloaded)
        .and_then(|range| check(range, false))
        .or_else(|| {
            request
                .main_storage_write()
                .and_then(|range| check(range, true))
        })
}

#[cfg(test)]
#[path = "tests/translation_tests.rs"]
mod tests;
