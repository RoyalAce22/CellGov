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
const UNMAPPED: u64 = 0x3_0000;
/// A span of the main region that the MFC does not translate.
const MFC_UNMAPPED: u64 = MAIN + 0x800;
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
        Region::new(STRADDLE, 0x2000, "straddle", PageSize::Page4K),
    ])
    .map(|mut memory| {
        memory.declare_mfc_unmapped(MFC_UNMAPPED, 0x100);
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
fn a_transfer_that_no_region_backs_or_that_reaches_an_mfc_unmapped_span_raises_a_data_segment_fault(
) {
    // (the transfer's address, whether it faults). Sorted by address.
    for (ea, faults) in [
        (MFC_UNMAPPED - 16, false),
        (MFC_UNMAPPED - 8, true),
        (MFC_UNMAPPED + 0xF0, true),
        (MFC_UNMAPPED + 0x100, false),
        (UNMAPPED, true),
    ] {
        let expected = faults.then_some(MfcCommandError::DataSegment { ea });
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
