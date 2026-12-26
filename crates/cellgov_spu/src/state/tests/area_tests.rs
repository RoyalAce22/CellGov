//! The bytes and the quadwords that an SPU behind an area records.

use super::*;

#[test]
fn each_landed_byte_and_each_stored_quadword_counts_as_written_and_only_a_store_drains() {
    let mut state = SpuState::new();
    // An SPU behind no area records nothing.
    state.note_stored_quadword(0);
    assert_eq!(state.unwritten_byte(0, 16), None);
    assert_eq!(state.drain_stored_quadwords(), []);

    state.enter_area();
    assert_eq!(state.unwritten_byte(0, 16), Some(0));
    // The landing wraps at the end of the local store.
    state.write_ls_wrapped(0x3_FFFE, &[1, 2, 3, 4]);
    // The store at 0x3_FFF0 below covers the two bytes at the end too.
    assert_eq!(state.unwritten_byte(0x3_FFFE, 2), None);
    assert_eq!(state.unwritten_byte(0x3_FFFD, 3), Some(0x3_FFFD));
    for quadword in [0x20, 0x3F0, 0x400, 0x410, 0x3_FFF0] {
        state.note_stored_quadword(quadword);
    }
    let rows = [
        ((0, 2), None),
        ((0, 3), Some(2)),
        ((0x20, 16), None),
        ((0x20, 17), Some(0x30)),
        ((0x1F, 2), Some(0x1F)),
        ((0x3F0, 0x30), None),
        ((0x3_FFF0, 16), None),
    ];
    for ((at, len), unwritten) in rows {
        assert_eq!(state.unwritten_byte(at, len), unwritten, "{at:#x}, {len}");
    }
    let copy = state.clone();
    let drained = [(0x20, 0x10), (0x3F0, 0x30), (0x3_FFF0, 0x10)];
    assert_eq!(state.drain_stored_quadwords(), drained);
    assert_eq!(state.drain_stored_quadwords(), []);
    // A copy keeps its own record.
    assert_ne!(copy, state);
    let mut into = SpuState::new();
    into.clone_from(&copy);
    assert_eq!(into.drain_stored_quadwords(), drained);
}
