//! The virtual UART group hashes the AV manager's reply buffer as one object
//! of its own lane source.

use crate::group::uart::{UartChange, UartState};
use cellgov_mem::lanes::{contribution, LaneIndex};

fn after(writes: &[&[u8]]) -> UartState {
    let mut state = UartState::default();
    for replies in writes {
        state.apply(UartChange::AvRepliesWritten(replies.to_vec()));
    }
    state
}

#[test]
fn the_term_covers_each_byte_that_the_buffer_keeps() {
    let lane = |field, slot, value| contribution(LaneIndex::new(246, 0, field, slot), value);
    let term = |lanes: &[u128]| lanes.iter().copied().fold(0u128, u128::wrapping_add);
    let long: &[u8] = &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10];
    for (writes, expected) in [
        (&[][..], 0),
        (&[&[0, 0, 0][..]][..], 0),
        (
            &[long][..],
            term(&[
                lane(0, 0, 1),
                lane(1, 0, 0x0102_0304_0506_0708),
                lane(1, 1, 0x090A_0000_0000_0000),
            ]),
        ),
        // Shorter replies leave the bytes after them.
        (
            &[long, &[0xA1, 0xA2]][..],
            term(&[
                lane(0, 0, 1),
                lane(1, 0, 0xA1A2_0304_0506_0708),
                lane(1, 1, 0x090A_0000_0000_0000),
            ]),
        ),
        (
            &[long, &[7, 0, 0, 0, 0, 0, 0, 0, 0, 0]][..],
            term(&[lane(0, 0, 1), lane(1, 0, 0x0700_0000_0000_0000)]),
        ),
    ] {
        assert_eq!(after(writes).sync_term(), expected, "{writes:?}");
    }
}
