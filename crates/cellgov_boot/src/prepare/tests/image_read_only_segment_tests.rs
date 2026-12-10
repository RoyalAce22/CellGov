//! The protection of the program's read-only data page, which the
//! `spu_mfc_storage_exception` and `spu_mfc_segment_access` captures read.
//!
//! On the console an SPU put to the program's read-only data raises the
//! MFC data-storage interrupt, and the line keeps its value.

use cellgov_mem::{ByteRange, GuestAddr, GuestMemory, MemError, RegionAccess, READ_ONLY};
use cellgov_ps3_abi::lv2::spu::event;

use super::{code_floor, fence_title_memory, image_regions};

/// The smallest main region the boot makes.
const MAIN_FLOOR: usize = 0x4000_0000;

/// The value in the first word of the probe's read-only line.
const READ_ONLY_VALUE: u32 = 0x5EED_0001;

/// The bytes the probe's put moves.
const LINE: u64 = 128;

/// The p_flags of the probe's segments: `PF_X | PF_R`; `PF_R | PF_W`;
/// `PF_R` with SPU read; `PF_R | PF_W` with SPU read and write.
const TEXT: u32 = 0x5;
const DATA: u32 = 0x6;
const RODATA: u32 = 0x40_0004;
const BSS: u32 = 0x60_0006;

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
fn the_read_only_data_page_refuses_writes_in_cellgov_as_an_spu_put_on_the_console() {
    let path =
        cellgov_micro_suite::required_capture!("spu_mfc_storage_exception", "cgov_frame.bin");
    let p = cellgov_micro_suite::frame_payload(&path);
    let word = |at: usize| u32::from_be_bytes(p[at..at + 4].try_into().expect("4 bytes"));
    assert_eq!(word(0), 0, "no step of the probe failed");
    let read_only = u64::from(word(12));
    // Case 1, the put to the read-only line.
    let case = 16 + 68;
    assert_eq!(word(case), 0, "the event came");
    assert_eq!(word(case + 12), event::EXCEPTION_MFC_STORAGE);
    assert_eq!(
        u64::from(word(case + 16)) << 32 | u64::from(word(case + 20)),
        read_only,
        "MFC_DAR"
    );
    assert_eq!(word(case + 60), READ_ONLY_VALUE, "the line kept its value");

    // The PT_LOADs of the ELF the console ran: text, data, the read-only
    // data that holds the line, then the uninitialized data on the next
    // page.
    let page = read_only & !0xFFFF;
    let image = elf(&[
        (0x1_0000, 0x2E20, TEXT),
        (0x2_0000, 0xDF0, DATA),
        (page, 0x1A0, RODATA),
        (page + 0x1_0000, 0x8_0410, BSS),
    ]);
    let mut memory = GuestMemory::from_regions(image_regions(
        MAIN_FLOOR,
        RegionAccess::ReservedZeroReadable,
        RegionAccess::ReservedZeroReadable,
    ))
    .expect("the boot regions tile");
    cellgov_ppu::loader::load_ppu_elf(
        &image,
        &mut memory,
        &mut cellgov_ppu::state::PpuState::new(),
    )
    .expect("the image loads");
    fence_title_memory(&mut memory);
    let line = ByteRange::new(GuestAddr::new(read_only), LINE).expect("in range");
    assert_eq!(
        memory.validate_write(line, LINE as usize),
        Err(MemError::ReservedWrite {
            addr: read_only,
            region: READ_ONLY
        })
    );
}

/// The console refuses an SPU put at offset 0xFF80 of the page of a
/// read-only segment of 0x1A0 bytes, in a program with a segment above it.
/// The image here is the probe's with the uninitialized data left out, so
/// the read-only segment is the top PT_LOAD; the next test holds that
/// layout against a capture of its own. The boot's code floor is the next
/// page.
#[test]
fn the_whole_page_of_a_read_only_top_segment_refuses_writes_as_an_spu_put_on_the_console() {
    let path = cellgov_micro_suite::required_capture!("spu_mfc_segment_access", "cgov_frame.bin");
    let p = cellgov_micro_suite::frame_payload(&path);
    let word = |at: usize| u32::from_be_bytes(p[at..at + 4].try_into().expect("4 bytes"));
    assert_eq!(word(0), 0, "no step of the probe failed");
    assert_eq!(word(8), 8, "the probe ran eight cases");
    let read_only = u64::from(word(12));
    let page = read_only & !0xFFFF;
    // (case, the put's offset in the page). Sorted by case.
    let cases = [(6, 0xF80), (7, 0xFF80)];
    for (k, offset) in cases {
        let at = 16 + 72 * k;
        let line = page + offset;
        assert_eq!(u64::from(word(at + 68)), line, "case {k}: the line");
        assert_eq!(word(at), 0, "case {k}: the event came");
        assert_eq!(word(at + 12), event::EXCEPTION_MFC_STORAGE, "case {k}");
        assert_eq!(
            u64::from(word(at + 16)) << 32 | u64::from(word(at + 20)),
            line,
            "case {k}: MFC_DAR"
        );
    }

    let image = elf(&[
        (0x1_0000, 0x2E20, TEXT),
        (0x2_0000, 0xDF0, DATA),
        (page, 0x1A0, RODATA),
    ]);
    let required = cellgov_ppu::loader::required_memory_size(&image).expect("the headers parse");
    let mut memory = GuestMemory::from_regions(image_regions(
        MAIN_FLOOR,
        RegionAccess::ReservedZeroReadable,
        RegionAccess::ReservedZeroReadable,
    ))
    .expect("the boot regions tile");
    cellgov_ppu::loader::load_ppu_elf(
        &image,
        &mut memory,
        &mut cellgov_ppu::state::PpuState::new(),
    )
    .expect("the image loads");
    fence_title_memory(&mut memory);
    for (k, offset) in cases {
        let line = ByteRange::new(GuestAddr::new(page + offset), LINE).expect("in range");
        assert_eq!(
            memory.validate_write(line, LINE as usize),
            Err(MemError::ReservedWrite {
                addr: page + offset,
                region: READ_ONLY
            }),
            "case {k}"
        );
    }
    let floor = u64::from(code_floor(required).expect("the floor fits"));
    let first = ByteRange::new(GuestAddr::new(floor), LINE).expect("in range");
    assert_eq!(
        memory.validate_write(first, LINE as usize),
        Ok(()),
        "the boot's code floor 0x{floor:x} is writable"
    );
}

/// The console ends the process at a PPU store to offset 0xFF80 of the page
/// of a read-only segment of 0x100 bytes that is the highest PT_LOAD of
/// its program: the probe keeps every variable in the segment of the
/// initialized data, so no uninitialized data segment lies above it.
#[test]
fn a_store_in_the_page_tail_of_a_read_only_top_segment_ends_the_process_on_the_console_and_refuses_in_cellgov(
) {
    // The marker of a progress record, "PROG".
    const PROGRESS: u32 = 0x5052_4F47;
    let path =
        cellgov_micro_suite::required_capture!("ppu_store_rodata_top_tail", "cgov_frame.bin");
    let p = cellgov_micro_suite::frame_payload(&path);
    let word = |at: usize| u32::from_be_bytes(p[at..at + 4].try_into().expect("4 bytes"));
    assert_eq!(word(0), PROGRESS, "the run ended before it finished");
    assert_eq!(word(4), 2, "the run ended at the store");
    let at = u64::from(word(12));
    assert_eq!(at & 0xFFFF, 0xFF80, "the store is in the last 4 KiB page");

    let image = elf(&[
        (0x1_0000, 0x4F0, TEXT),
        (0x2_0000, 0xF0, DATA),
        (at & !0xFFFF, 0x100, RODATA),
    ]);
    let required = cellgov_ppu::loader::required_memory_size(&image).expect("the headers parse");
    assert_eq!(required as u64, (at & !0xFFFF) + 0x100, "the top segment");
    let mut memory = GuestMemory::from_regions(image_regions(
        MAIN_FLOOR,
        RegionAccess::ReservedZeroReadable,
        RegionAccess::ReservedZeroReadable,
    ))
    .expect("the boot regions tile");
    cellgov_ppu::loader::load_ppu_elf(
        &image,
        &mut memory,
        &mut cellgov_ppu::state::PpuState::new(),
    )
    .expect("the image loads");
    fence_title_memory(&mut memory);
    let store = ByteRange::new(GuestAddr::new(at), 4).expect("in range");
    assert_eq!(
        memory.validate_write(store, 4),
        Err(MemError::ReservedWrite {
            addr: at,
            region: READ_ONLY
        })
    );
}
