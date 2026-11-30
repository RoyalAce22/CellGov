//! A table search that reads a page table entry group holding a byte a
//! device owns stops at that byte's real address. A group that no storage
//! holds stays the checkstop.

use super::*;
use crate::exec::PpuFault;
use crate::fault_codes::{FAULT_CHECKSTOP, FAULT_DEVICE_OWNED_TABLE};
use cellgov_exec::LocalDiagnostics;

/// The primary group of page [`PAGE`] of the segment.
const PAGE_GROUP: u64 = HTAB + ((VSID ^ PAGE) & 0x7FF) * 128;
/// The first owned byte: slot 4 of that group, past the entry in slot 0.
const OWNED_IN_GROUP: u64 = PAGE_GROUP + 0x40;
/// The secondary group of page [`PAGE`] of the segment.
const SECONDARY_GROUP: u64 = HTAB + (!(VSID ^ PAGE) & 0x7FF) * 128;

/// [`memory`] with `size` bytes and a device that owns the 8 bytes from
/// real `owned`. The function writes the entry of page [`PAGE`] only
/// when the memory holds its group.
fn table_memory(size: usize, owned: u64) -> GuestMemory {
    let mut mem = GuestMemory::new(size);
    map_page(&mut mem, 0, CODE_RA);
    if PAGE_GROUP + 128 <= size as u64 {
        map_page(&mut mem, PAGE, DATA_RA);
    }
    put(&mut mem, CODE_RA, &LWZ.to_be_bytes());
    mem.declare_unmodelled(SPAN, 0x1000).unwrap();
    mem.declare_registers(&[(SPAN, RegisterWord::known(owned as u32))], refuse)
        .unwrap();
    mem.declare_register_owner(SPAN, at_word).unwrap();
    mem
}

#[test]
fn a_search_that_reads_an_owned_byte_of_its_group_stops_at_that_byte() {
    let mem = table_memory(0x8_0000, OWNED_IN_GROUP);
    let (r, effects, unit) = run(kernel_unit(), &mem, PAGE_EA);
    assert_eq!(
        stop(&r),
        (
            Some(FaultKind::Guest(FAULT_DEVICE_OWNED_TABLE)),
            None,
            Some(OWNED_IN_GROUP),
            None
        )
    );
    assert_eq!(writes(&effects), 0);
    assert_eq!(unit.state().pc, SEGMENT);
}

/// [CBE-Handbook p:87 s:4.2.6.4] A table lookup searches the primary group, and the secondary group only when the primary holds no match.
#[test]
fn a_search_that_matches_in_the_primary_group_does_not_read_an_owned_secondary_group() {
    let mem = table_memory(0x8_0000, SECONDARY_GROUP + 0x10);
    let (r, _, unit) = run(kernel_unit(), &mem, PAGE_EA);
    assert_eq!(r.fault, None);
    assert_eq!(unit.state().gpr[4], 0);
}

#[test]
fn a_search_that_cannot_read_either_group_stops_at_the_primary_group() {
    let mut mem = table_memory(0x8_0000, OWNED_IN_GROUP);
    // A second device owns 8 bytes of the secondary group.
    let second = SPAN + 4;
    let owned = RegisterWord::known((SECONDARY_GROUP + 0x10) as u32);
    mem.declare_registers(&[(second, owned)], refuse).unwrap();
    mem.declare_register_owner(second, at_word).unwrap();
    assert_eq!(
        mem.owned_in(SECONDARY_GROUP, 128),
        Some((SECONDARY_GROUP + 0x10, second))
    );
    let (r, _, _) = run(kernel_unit(), &mem, PAGE_EA);
    assert_eq!(
        stop(&r),
        (
            Some(FaultKind::Guest(FAULT_DEVICE_OWNED_TABLE)),
            None,
            Some(OWNED_IN_GROUP),
            None
        )
    );
}

#[test]
fn a_search_of_a_group_that_no_storage_holds_checkstops() {
    // The memory ends at the page's group, so the code page's group,
    // 0x200 bytes lower, is held.
    let mem = table_memory(PAGE_GROUP as usize, SPAN + 0x800);
    let (r, _, _) = run(kernel_unit(), &mem, PAGE_EA);
    assert_eq!(
        stop(&r),
        (Some(FaultKind::Guest(FAULT_CHECKSTOP)), None, None, None)
    );
}

#[test]
fn the_owned_table_stop_is_the_unmodelled_class_with_detail_4() {
    let fault = PpuFault::DeviceOwnedTable { ra: OWNED_IN_GROUP };
    assert_eq!(FAULT_DEVICE_OWNED_TABLE, 0x0117_0004);
    assert_eq!(fault.guest_code(), FAULT_DEVICE_OWNED_TABLE);
    assert_eq!(fault.class(), PpuFaultClass::Unmodelled);
    assert_eq!(
        PpuFaultClass::of_code(FAULT_DEVICE_OWNED_TABLE),
        Some(PpuFaultClass::Unmodelled)
    );
    assert!(!fault.class().is_interrupt());
}

#[test]
fn the_owned_table_stop_fills_only_the_real_address() {
    let fault = PpuFault::DeviceOwnedTable { ra: OWNED_IN_GROUP };
    let mut diag = LocalDiagnostics::default();
    fault.annotate(SEGMENT, &mut diag);
    assert_eq!(diag.faulting_ra, Some(OWNED_IN_GROUP));
    assert_eq!(diag.faulting_ea, None);
    assert_eq!(diag.interrupt, None);
    assert_eq!(diag.data_access, None);
}
