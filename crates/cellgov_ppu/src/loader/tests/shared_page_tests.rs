//! The loader refuses an image whose read-only segment, one with PF_R and
//! neither PF_W nor PF_X, shares a 64 KiB page with a writable segment.
//!
//! The evidence is weak, and only these two runs hold it:
//! - The console gave no result file for `ppu_store_shared_rodata_page`,
//!   whose read-write segment starts 0x800 bytes into the page of its
//!   read-only segment. Not even the progress record before its first
//!   access came, and the console stayed up. A refusal at process
//!   creation and a fault before `main` both fit that absence.
//! - The console ran its control, `ppu_store_offset_rodata_page`, whose
//!   read-write segment starts 0x800 bytes into the next page.

use super::*;
use crate::state::PpuState;
use cellgov_mem::GuestMemory;

/// `PF_X | PF_R`.
const TEXT: u32 = 5;
/// `PF_R`.
const RODATA: u32 = 4;
/// `PF_R | PF_W`.
const DATA: u32 = 6;
/// No `PF_R`, `PF_W` or `PF_X`.
const NO_ACCESS: u32 = 0;

/// The "STRD" marker of a run that did every store.
const DONE: u32 = 0x5354_5244;

/// The PT_LOADs of a case, as address, memory size and flags.
type Loads<'a> = &'a [(u64, u64, u32)];

/// The refusal of a case as the read-only segment, the writable segment
/// and the page, or `None` when the image loads.
type Refusal = Option<(usize, usize, u64)>;

/// An ELF64 big-endian PPC64 image whose PT_LOADs are `(vaddr, memsz,
/// flags)`, each with no file bytes.
fn elf(loads: &[(u64, u64, u32)]) -> Vec<u8> {
    let mut data = vec![0u8; 64 + 56 * loads.len()];
    data[0..4].copy_from_slice(&[0x7F, b'E', b'L', b'F']);
    data[4] = 2;
    data[5] = 2;
    data[6] = 1;
    data[18..20].copy_from_slice(&21u16.to_be_bytes());
    data[32..40].copy_from_slice(&64u64.to_be_bytes());
    data[54..56].copy_from_slice(&56u16.to_be_bytes());
    data[56..58].copy_from_slice(&(loads.len() as u16).to_be_bytes());
    for (slot, &(vaddr, memsz, flags)) in loads.iter().enumerate() {
        let ph = 64 + 56 * slot;
        data[ph..ph + 4].copy_from_slice(&1u32.to_be_bytes());
        data[ph + 4..ph + 8].copy_from_slice(&flags.to_be_bytes());
        data[ph + 16..ph + 24].copy_from_slice(&vaddr.to_be_bytes());
        data[ph + 40..ph + 48].copy_from_slice(&memsz.to_be_bytes());
    }
    data
}

#[test]
fn a_read_only_and_a_writable_segment_in_one_page_are_refused_as_the_console_gives_no_result() {
    assert_eq!(
        cellgov_micro_suite::capture_gap!("ppu_store_shared_rodata_page"),
        "not-portable",
        "the console gave no result for the shared page"
    );
    let path =
        cellgov_micro_suite::required_capture!("ppu_store_offset_rodata_page", "cgov_frame.bin");
    let p = cellgov_micro_suite::frame_payload(&path);
    let word = |i: usize| u32::from_be_bytes(p[4 * i..4 * i + 4].try_into().expect("4 bytes"));
    assert_eq!(word(0), DONE, "the console ran the control");
    let offset = u64::from(word(2)) & 0xFFFF;
    assert_eq!(offset, 0x800, "the control's line starts 0x800 in");
    // The page of the read-only segment, placed low so that memory is small.
    let page = 0x4_0000;
    let line = page + 0x1_0000 + offset;

    // (PT_LOADs, the refusal, or None when the image loads). Sorted by
    // the writable segment's place: the console's control in the next
    // page, then the shared page from inside, from the page below ending
    // where the read-only page starts, from the page below reaching into
    // it, as a segment with PF_W and PF_X, and listed before the read-only
    // one. A segment with no PF_R is no capture's read-only segment, so
    // one that shares the page loads.
    let cases: [(Loads, Refusal); 7] = [
        (
            &[
                (0x1_0000, 0x100, TEXT),
                (page, 0x1A0, RODATA),
                (line, 0x80, DATA),
            ],
            None,
        ),
        (
            &[
                (0x1_0000, 0x100, TEXT),
                (page, 0x1A0, RODATA),
                (page + offset, 0x80, DATA),
            ],
            Some((1, 2, page)),
        ),
        (
            &[
                (0x1_0000, 0x100, TEXT),
                (page, 0x1A0, NO_ACCESS),
                (page + offset, 0x80, DATA),
            ],
            None,
        ),
        (
            &[(page - 0x1000, 0x1000, DATA), (page, 0x1A0, RODATA)],
            None,
        ),
        (
            &[(page - 0x1000, 0x1200, DATA), (page + 0x400, 0x100, RODATA)],
            Some((1, 0, page)),
        ),
        (
            &[(page, 0x1A0, RODATA), (page + 0xF000, 0x10, TEXT | DATA)],
            Some((0, 1, page)),
        ),
        (
            &[
                (page + offset, 0x80, DATA),
                (0x1_0000, 0x100, TEXT),
                (page, 0x1A0, RODATA),
            ],
            Some((2, 0, page)),
        ),
    ];
    for (loads, refusal) in cases {
        let mut mem = GuestMemory::new(0x8_0000);
        let got = load_ppu_elf(&elf(loads), &mut mem, &mut PpuState::new()).map(|_| ());
        let want = refusal.map_or(Ok(()), |(read_only_segment, writable_segment, page)| {
            Err(LoadError::SharedPage {
                read_only_segment,
                writable_segment,
                page,
            })
        });
        assert_eq!(got, want, "{loads:x?}");
        if refusal.is_some() {
            assert_eq!(mem.code_spans(), [], "{loads:x?}: no segment was loaded");
        }
    }
}
