//! The MFC's view of a program image: the pages of each segment that
//! carries no SPU flag.

use cellgov_mem::GuestMemory;
use cellgov_ps3_abi::format::elf::{PF_SPU_R, PF_SPU_W};
use cellgov_ps3_abi::hw::address_space::PS3_IMAGE_PAGE_SIZE;

use super::phdr::program_header_table;
use super::{read_u32, LoadError, LoadSegment};

/// Record in `memory` the pages of each segment of `data` that carries
/// neither PF_SPU_R nor PF_SPU_W, as spans that the MFC does not
/// translate. `image_end` is the end of the highest segment.
///
/// A recorded span covers the whole [`PS3_IMAGE_PAGE_SIZE`] pages that
/// hold the segment, with these bytes left out:
///
/// - the bytes at or past `image_end`, where the boot places its own
///   code;
/// - the bytes of each segment with an SPU flag.
///
/// The reference console refuses a put or a get there as a
/// data-segment fault:
///
/// - on a line of the text and of the PPU data segment
///   (`spu_mfc_segment_access`);
/// - on a line of the same pages past each segment's end
///   (`spu_mfc_segment_pages`).
///
/// The spans hold only the pages of the image. They leave out the PPU
/// thread's stack, where the reference console refuses a put as a
/// data-segment fault, and the memory that the process allocates, where
/// it takes one (`spu_mfc_segment_edges`).
///
/// # Errors
///
/// Any [`program_header_table`] refusal.
pub(super) fn declare_mfc_unmapped_pages(
    memory: &mut GuestMemory,
    data: &[u8],
    segments: &[LoadSegment],
    image_end: u64,
) -> Result<(), LoadError> {
    let table = program_header_table(data)?;
    // `p_flags` is the word at byte 4 of the program header, as
    // `read_pt_loads` reads it.
    let spu_mapped =
        |s: &LoadSegment| read_u32(data, table.slot(s.index) + 4) & (PF_SPU_R | PF_SPU_W) != 0;
    let page = PS3_IMAGE_PAGE_SIZE;
    let mut mapped: Vec<(u64, u64)> = segments
        .iter()
        .filter(|s| s.memsz != 0 && spu_mapped(s))
        .map(|s| (s.vaddr, s.vaddr.saturating_add(s.memsz)))
        .collect();
    mapped.sort_unstable();
    for seg in segments.iter().filter(|s| s.memsz != 0 && !spu_mapped(s)) {
        let lo = seg.vaddr & !(page - 1);
        let end = seg.vaddr.saturating_add(seg.memsz);
        let hi = end
            .checked_next_multiple_of(page)
            .unwrap_or(end)
            .min(image_end.max(end));
        let mut at = lo;
        for &(start, stop) in &mapped {
            if start > at {
                memory.declare_mfc_unmapped(at, start.min(hi) - at);
            }
            at = at.max(stop);
            if at >= hi {
                break;
            }
        }
        if at < hi {
            memory.declare_mfc_unmapped(at, hi - at);
        }
    }
    Ok(())
}
