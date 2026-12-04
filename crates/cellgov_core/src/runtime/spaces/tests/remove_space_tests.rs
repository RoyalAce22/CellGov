//! A removed child space leaves neither of its two maps behind.

use cellgov_mem::GuestMemory;
use cellgov_time::Budget;

use super::*;
use crate::runtime::state::Runtime;

const CHILD: AddressSpaceId = AddressSpaceId::new(1);

#[test]
fn a_removed_space_drops_its_memory_and_reservation_table_and_frees_its_id() {
    let mut rt = Runtime::new(GuestMemory::new(16), Budget::new(4), 100);
    rt.create_address_space(CHILD).expect("space 1 is free");
    assert!(rt.spaces.extra.contains_key(&CHILD));
    assert!(rt.spaces.extra_reservations.contains_key(&CHILD));

    rt.spaces.remove_space(CHILD);

    assert!(!rt.spaces.extra.contains_key(&CHILD));
    assert!(!rt.spaces.extra_reservations.contains_key(&CHILD));
    assert_eq!(rt.create_address_space(CHILD), Ok(()));
}
