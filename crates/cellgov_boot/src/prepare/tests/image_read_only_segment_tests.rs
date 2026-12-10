//! The protection of the program's read-only data page, which the
//! `spu_mfc_storage_exception` capture reads.
//!
//! On the console an SPU put to the program's read-only data raises the
//! MFC data-storage interrupt, and the line keeps its value. CellGov
//! backs the whole EBOOT load region with the one read-write main
//! region, so the page takes the write. The test holds that gap exactly
//! and fails when the page stops taking writes.

use cellgov_mem::{ByteRange, GuestAddr, GuestMemory, RegionAccess};
use cellgov_ps3_abi::lv2::spu::event;

use super::image_regions;

/// The smallest main region the boot makes.
const MAIN_FLOOR: usize = 0x4000_0000;

/// The value in the first word of the probe's read-only line.
const READ_ONLY_VALUE: u32 = 0x5EED_0001;

/// The bytes the probe's put moves.
const LINE: u64 = 128;

#[test]
fn the_read_only_data_page_takes_writes_in_cellgov_but_refuses_an_spu_put_on_the_console() {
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

    let memory = GuestMemory::from_regions(image_regions(
        MAIN_FLOOR,
        RegionAccess::ReservedZeroReadable,
        RegionAccess::ReservedZeroReadable,
    ))
    .expect("the boot regions tile");
    let line = ByteRange::new(GuestAddr::new(read_only), LINE).expect("in range");
    let region = memory
        .regions()
        .find(|r| r.base() <= read_only && read_only + LINE <= r.base() + r.size())
        .expect("a region holds the line");
    assert_eq!(
        (
            region.label(),
            region.access(),
            memory.validate_write(line, LINE as usize).is_ok()
        ),
        ("main", RegionAccess::ReadWrite, true),
        "the known defect changed: CellGov no longer maps the read-only data page \
         read-write; assert that it refuses the put"
    );
}
