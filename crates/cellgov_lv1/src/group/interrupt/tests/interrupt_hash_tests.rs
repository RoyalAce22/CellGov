use super::*;
use cellgov_mem::lanes::{contribution, LaneIndex};

fn registration(thread: u8, lpar_address: u64) -> IrqStateBitmapRegistration {
    IrqStateBitmapRegistration {
        key: IrqStateBitmapKey { ppe_id: 1, thread },
        lpar_address,
    }
}

#[test]
fn a_bitmap_state_with_no_bitmap_adds_no_term() {
    assert_eq!(IrqStateBitmapState::default().sync_term(), 0);
}

#[test]
fn irq_state_bitmap_sync_term_lane_vector_golden() {
    // Use different PPE and thread ids so exchanged fields change the sum.
    let key = IrqStateBitmapKey {
        ppe_id: 5,
        thread: 1,
    };
    let mut registered = IrqStateBitmapState::default();
    registered.register(IrqStateBitmapRegistration {
        key,
        lpar_address: 0x0036_93c0,
    });
    let mut stored = IrqStateBitmapState::default();
    stored.store(IrqStateBitmapStorage {
        key,
        real_address: 0x1200_0040,
    });
    for (name, bitmaps, source, address) in [
        ("registration", registered, 81, 0x0036_93c0),
        ("storage", stored, 150, 0x1200_0040),
    ] {
        let lane = |field, value| contribution(LaneIndex::new(source, 0, field, 0), value);
        let sum = [lane(0, 1), lane(1, 5), lane(2, 1), lane(3, address)]
            .into_iter()
            .fold(0u128, u128::wrapping_add);
        assert_eq!(bitmaps.sync_term(), sum, "{name}");
    }
    // Each object's id is its index in key order: thread 0 is object 0.
    let mut two = IrqStateBitmapState::default();
    for (thread, real_address) in [(1, 0x1200_0040), (0, 0x1200_0080)] {
        two.store(IrqStateBitmapStorage {
            key: IrqStateBitmapKey { ppe_id: 5, thread },
            real_address,
        });
    }
    let lane = |object, field, value| contribution(LaneIndex::new(150, object, field, 0), value);
    let sum = [
        lane(0, 0, 1),
        lane(0, 1, 5),
        lane(0, 2, 0),
        lane(0, 3, 0x1200_0080),
        lane(1, 0, 1),
        lane(1, 1, 5),
        lane(1, 2, 1),
        lane(1, 3, 0x1200_0040),
    ]
    .into_iter()
    .fold(0u128, u128::wrapping_add);
    assert_eq!(two.sync_term(), sum, "two stored bitmaps");
}

#[test]
fn each_thread_and_each_address_moves_the_term() {
    let mut first = IrqStateBitmapState::default();
    first.register(registration(0, 0x0036_9140));
    let mut both = first.clone();
    both.register(registration(1, 0x0036_93c0));
    let mut moved = first.clone();
    moved.register(registration(0, 0x0036_9180));
    let mut other_thread = IrqStateBitmapState::default();
    other_thread.register(registration(1, 0x0036_9140));
    assert_ne!(first.sync_term(), 0);
    assert_ne!(both.sync_term(), first.sync_term());
    assert_ne!(moved.sync_term(), first.sync_term());
    assert_ne!(other_thread.sync_term(), first.sync_term());
}

#[test]
fn a_second_registration_of_one_thread_replaces_the_first() {
    let mut bitmaps = IrqStateBitmapState::default();
    bitmaps.register(registration(0, 0x0036_9180));
    bitmaps.register(registration(0, 0x0036_9140));
    let mut once = IrqStateBitmapState::default();
    once.register(registration(0, 0x0036_9140));
    assert_eq!(bitmaps, once);
    assert_eq!(bitmaps.sync_term(), once.sync_term());
    assert_eq!(bitmaps.bitmaps().len(), 1);
}
