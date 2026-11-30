//! The entries of a group half that a search reads show the R and C
//! bytes that earlier accesses of the same batch wrote.

use super::*;

/// The group's real address.
const GROUP: u64 = 0x100;

fn at(ra: u64) -> ByteRange {
    ByteRange::new(GuestAddr::new(ra), 1).unwrap()
}

fn memory() -> GuestMemory {
    let mut mem = GuestMemory::new(0x400);
    let bytes = [0x11; PTEG_BYTES];
    mem.apply_commit(
        ByteRange::new(GuestAddr::new(GROUP), PTEG_BYTES as u64).unwrap(),
        &bytes,
    )
    .unwrap();
    mem
}

#[test]
fn a_pending_write_to_an_entry_of_the_half_replaces_that_byte_of_the_entry() {
    let mem = memory();
    let slot_2_last = GROUP + 2 * PTE_BYTES as u64 + 15;
    let entries = read_pteg_half(&mem, GROUP, PtegHalf::Even, &[(at(slot_2_last), 0x80)]).unwrap();
    let mut expected = [0x11; PTEG_HALF_BYTES];
    expected[PTE_BYTES + 15] = 0x80;
    assert_eq!(entries, expected);
}

#[test]
fn a_pending_write_to_the_first_byte_of_an_odd_entry_leaves_the_even_half_as_memory_holds_it() {
    let mem = memory();
    let slot_1_first = GROUP + PTE_BYTES as u64;
    let entries = read_pteg_half(&mem, GROUP, PtegHalf::Even, &[(at(slot_1_first), 0x80)]).unwrap();
    assert_eq!(entries, [0x11; PTEG_HALF_BYTES]);
}
