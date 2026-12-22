//! The secondary and indirect OPD table scanners.

use cellgov_mem::be::read_u32;

use super::phdr::pt_load_segments;
use super::process_param::pt_load_file_to_guest;

/// Secondary OPD pointer table located by 8-byte header signature.
///
/// The tables sit in `.data`, outside the PRX_PARAM import area, so no
/// header locates them. The CRT0 walker patches each slot with an HLE
/// OPD address at runtime. The cross-runner classifier covers them
/// under the `HleOpdSlot` rule.
///
/// Observed layout in two retail title executables: header
/// `04 02 NN 00  00 NN 00 00` with NN a sequence-number byte, then
/// 0x60 bytes of slots; two adjacent tables per title.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SecondaryOpdTable {
    /// Guest virtual address of the table's first byte (header).
    pub guest_addr: u64,
    /// Total table size in bytes (header + slot array).
    pub size: u64,
}

/// Total size of one secondary OPD table (header + slot array).
pub const SECONDARY_OPD_TABLE_SIZE: u64 = 0x68;

/// Locate every secondary OPD table in `data` by header-signature
/// scan over the EBOOT file, in file order.
///
/// A candidate outside every PT_LOAD file range is refused, by the
/// filter that [`find_sys_process_param`](super::find_sys_process_param)
/// uses. The caller merges adjacent tables into one classifier range
/// when it needs one. The scan stride is 4 bytes, the alignment of an
/// OPD pointer.
pub fn find_secondary_opd_tables(data: &[u8]) -> Vec<SecondaryOpdTable> {
    let mut out = Vec::new();
    if data.len() < 8 {
        return out;
    }
    let mut i = 0usize;
    while i + 8 <= data.len() {
        let w0 = read_u32(data, i);
        let w1 = read_u32(data, i + 4);
        let w0_seq = (w0 >> 8) & 0xFF;
        let w1_seq = (w1 >> 16) & 0xFF;
        let header_match = (w0 & 0xFFFF_00FF) == 0x0402_0000
            && w0_seq != 0
            && (w1 & 0xFF00_FFFF) == 0
            && w1_seq != 0
            && w0_seq == w1_seq;
        if header_match {
            if let Some(guest_addr) = pt_load_file_to_guest(data, i) {
                out.push(SecondaryOpdTable {
                    guest_addr,
                    size: SECONDARY_OPD_TABLE_SIZE,
                });
                i += SECONDARY_OPD_TABLE_SIZE as usize;
                continue;
            }
        }
        i += 4;
    }
    out
}

/// One contiguous (id, ptr, opd_slot) triple-table observed in EBOOT
/// data. Field layout per row (4 bytes each):
///
/// - Bytes 0..4: caller-side identifier (counter, opcode, etc.).
/// - Bytes 4..8: pointer into the title's executable text segment.
/// - Bytes 8..12: OPD pointer slot. The CRT0 / PRX-link walker
///   rewrites this with an HLE OPD address at runtime. The address
///   differs per runner; the resolved function is the same.
///
/// [`find_indirect_opd_tables`] finds it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IndirectOpdTable {
    /// Guest virtual address of the table's first row's first byte.
    pub guest_addr: u64,
    /// Total table size in bytes (= `count * INDIRECT_OPD_TABLE_STRIDE`).
    pub size: u64,
}

/// Per-row stride of an indirect OPD table.
pub const INDIRECT_OPD_TABLE_STRIDE: u64 = 12;

/// Byte offset of the OPD pointer slot within one row.
pub const INDIRECT_OPD_TABLE_SLOT_OFFSET: u64 = 8;

/// Minimum consecutive rows required to claim an indirect-OPD-table
/// extent. Four rows suppress two-pointer coincidences and still catch
/// small tables.
const INDIRECT_OPD_TABLE_MIN_ROWS: usize = 4;

/// Locate every indirect-OPD table in `data` by scanning for runs of
/// 12-byte rows whose column-1 (bytes 4..8) is a pointer into the
/// title's executable PT_LOAD range. Each run that meets the row-count
/// threshold is one [`IndirectOpdTable`]. Callers find each row's OPD
/// slot at [`INDIRECT_OPD_TABLE_SLOT_OFFSET`].
///
/// The scan is 4-byte aligned and refuses a match outside every
/// PT_LOAD file range.
pub fn find_indirect_opd_tables(data: &[u8]) -> Vec<IndirectOpdTable> {
    let mut out = Vec::new();
    let Ok(segs) = pt_load_segments(data) else {
        return out;
    };
    let exec_ranges: Vec<std::ops::Range<u64>> = segs
        .iter()
        .filter(|s| s.executable)
        .map(|s| s.vaddr..s.vaddr.saturating_add(s.memsz))
        .collect();
    if exec_ranges.is_empty() {
        return out;
    }
    let is_code_ptr = |p: u32| -> bool {
        let p = u64::from(p);
        exec_ranges.iter().any(|r| r.contains(&p))
    };
    let stride = INDIRECT_OPD_TABLE_STRIDE as usize;

    let mut i = 0usize;
    while i + stride <= data.len() {
        let col1 = read_u32(data, i + 4);
        if !is_code_ptr(col1) {
            i += 4;
            continue;
        }
        let Some(start_addr) = pt_load_file_to_guest(data, i) else {
            i += 4;
            continue;
        };
        let mut rows = 1usize;
        let mut j = i + stride;
        while j + stride <= data.len() && is_code_ptr(read_u32(data, j + 4)) {
            rows += 1;
            j += stride;
        }
        if rows >= INDIRECT_OPD_TABLE_MIN_ROWS {
            out.push(IndirectOpdTable {
                guest_addr: start_addr,
                size: (rows as u64) * INDIRECT_OPD_TABLE_STRIDE,
            });
            i = j;
            continue;
        }
        i += stride;
    }
    out
}
