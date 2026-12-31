//! Checks that a request gives no event past the ones the kernel waits for,
//! against `tests/micro/lv2/lv2_type_1_spe_event_queue`.

use super::fixture::*;
use crate::group::spe::construct::capture_tests::peek_field;
use cellgov_ps3_abi::lv1::call::END_OF_INTERRUPT_EXT;

/// The doubleword `field` of the console capture.
fn captured(field: &str) -> u64 {
    peek_field("lv2_type_1_spe_event_queue", "event_queue.tsv", field)
}

#[test]
fn the_end_of_a_request_leaves_no_event_past_its_own() {
    assert_eq!(captured("spe_id"), SPE);
    // [OFW-4.93 lv2_kernel a:0x800000000004F27C-0x800000000004F290]
    assert_eq!(captured("queue"), 0x8000_0000_003D_DF48 + 128);
    assert_eq!(["first_event", "last_event"].map(captured), [0, 0]);

    let mut world = World::started(Inverts::default());
    world.step().expect("the start");
    world.take_mailbox();
    world.call(END_OF_INTERRUPT_EXT, [1, 1, 9]);
    assert_eq!([OUTLET, PORT].map(|id| world.pending(id)), [false, false]);
    world.queue(0, &[0x33; PLAIN_LEN], true);
    world.step().expect("the last block");
    assert_eq!([OUTLET, PORT].map(|id| world.pending(id)), [false, true]);
}
