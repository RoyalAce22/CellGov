//! The translation fault a main-storage transfer raises.
//!
//! [CBEA p:120 s:9.1.7] a segment fault raises the MFC data-segment interrupt; a mapping fault or a protection violation raises the MFC data-storage interrupt.

use cellgov_event::UnitId;
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory, PageSize, Region, RegionAccess};
use cellgov_ps3_abi::hw::ppu::CELL_EA_LIMIT;
use cellgov_time::GuestTicks;

use super::*;
use crate::{DmaDirection, DmaRequest};

const MAIN: u64 = 0x1_0000;
const RESERVED: u64 = 0x2_0000;
/// A page that no region holds, in the effective segment of `MAIN`.
const UNMAPPED: u64 = 0x3_0000;
/// A span of the main region that the MFC does not translate.
const MFC_UNMAPPED: u64 = MAIN + 0x800;
/// A region that the MFC does not translate at all, alone in its
/// effective segment.
const UNTRANSLATED: u64 = 0x1000_0000;
/// An effective segment that holds no region.
const EMPTY_SEGMENT: u64 = 0x2000_0000;
/// A page that ends at the end of its effective segment. The segment
/// after it holds no region.
const SEGMENT_END_PAGE: u64 = 0x4FFF_F000;
/// The first address of the effective segment after `SEGMENT_END_PAGE`.
const SEGMENT_AFTER: u64 = 0x5000_0000;
/// A region that straddles the end of the effective-address space: the
/// last 0x1000 bytes below the limit and 0x1000 bytes above it.
const STRADDLE: u64 = CELL_EA_LIMIT + 1 - 0x1000;

fn memory() -> GuestMemory {
    GuestMemory::from_regions(vec![
        Region::new(MAIN, 0x1000, "main", PageSize::Page4K),
        Region::with_access(
            RESERVED,
            0x1000,
            "reserved",
            PageSize::Page4K,
            RegionAccess::ReservedZeroReadable,
        ),
        Region::new(UNTRANSLATED, 0x1000, "untranslated", PageSize::Page4K),
        Region::new(SEGMENT_END_PAGE, 0x1000, "segment end", PageSize::Page4K),
        Region::new(STRADDLE, 0x2000, "straddle", PageSize::Page4K),
    ])
    .map(|mut memory| {
        memory.declare_mfc_unmapped(MFC_UNMAPPED, 0x100);
        memory.declare_mfc_unmapped(UNTRANSLATED, 0x1000);
        memory
    })
    .expect("disjoint regions")
}

fn fault(direction: DmaDirection, ea: u64) -> Option<MfcCommandError> {
    let main = ByteRange::new(GuestAddr::new(ea), 16).expect("range");
    let local = ByteRange::new(GuestAddr::new(0x100), 16).expect("range");
    let (src, dst) = match direction {
        DmaDirection::Put => (local, main),
        DmaDirection::Get => (main, local),
    };
    let request = DmaRequest::new(direction, src, dst, UnitId::new(0)).expect("matching sizes");
    translation_fault(
        &memory(),
        &DmaCompletion::new(request, GuestTicks::ZERO),
        true,
    )
}

#[test]
fn a_transfer_into_a_writable_region_raises_no_fault() {
    assert_eq!(fault(DmaDirection::Get, MAIN), None);
    assert_eq!(fault(DmaDirection::Put, MAIN), None);
}

#[test]
fn an_untranslated_or_unbacked_transfer_faults_by_whether_its_effective_segment_is_translated() {
    // The `spu_ea_bound`, `spu_mfc_segment_access` and
    // `spu_mfc_segment_edges` console captures show each cause.
    let segment = |ea| Some(MfcCommandError::DataSegment { ea });
    let storage = |ea| Some(MfcCommandError::DataStorage { ea });
    // (the transfer's address, the fault). A 16-byte transfer from
    // MAIN + 0xFF8 runs past the main region's end. A page that ends where
    // its segment ends does not make the next segment translated. Sorted
    // by address.
    for (ea, expected) in [
        (MFC_UNMAPPED - 16, None),
        (MFC_UNMAPPED - 8, segment(MFC_UNMAPPED - 8)),
        (MFC_UNMAPPED + 0xF0, segment(MFC_UNMAPPED + 0xF0)),
        (MFC_UNMAPPED + 0x100, None),
        (MAIN + 0xFF8, storage(MAIN + 0x1000)),
        (UNMAPPED, storage(UNMAPPED)),
        (UNTRANSLATED + 0x2000, segment(UNTRANSLATED + 0x2000)),
        (EMPTY_SEGMENT, segment(EMPTY_SEGMENT)),
        (SEGMENT_AFTER, segment(SEGMENT_AFTER)),
    ] {
        for direction in [DmaDirection::Get, DmaDirection::Put] {
            assert_eq!(fault(direction, ea), expected, "{direction:?} at {ea:#x}");
        }
    }
}

#[test]
fn a_put_into_a_backed_region_that_refuses_writes_raises_a_data_storage_fault() {
    assert_eq!(fault(DmaDirection::Get, RESERVED), None);
    assert_eq!(
        fault(DmaDirection::Put, RESERVED),
        Some(MfcCommandError::DataStorage { ea: RESERVED })
    );
}

#[test]
fn a_transfer_that_runs_past_the_effective_address_space_raises_a_data_segment_fault() {
    let last_byte_at_limit = CELL_EA_LIMIT - 15;
    let last_byte_past_limit = CELL_EA_LIMIT - 14;
    assert_eq!(fault(DmaDirection::Get, last_byte_at_limit), None);
    assert_eq!(fault(DmaDirection::Put, last_byte_at_limit), None);
    for direction in [DmaDirection::Get, DmaDirection::Put] {
        assert_eq!(
            fault(direction, last_byte_past_limit),
            Some(MfcCommandError::DataSegment {
                ea: last_byte_past_limit
            }),
            "{direction:?} into a backed range that ends past the limit"
        );
    }
}
