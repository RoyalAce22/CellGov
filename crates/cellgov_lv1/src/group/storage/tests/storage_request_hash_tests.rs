use super::*;
use cellgov_mem::lanes::{contribution, LaneIndex};

fn read(tag: u8) -> StorageRequest {
    StorageRequest {
        kind: StorageRequestKind::Read,
        device: 4,
        tag,
        region: 2,
        start: 8,
        count: 3,
        flags: 4,
        buffer: 0x9A_0000,
        due: GuestTicks::new(77),
        completion: None,
        caller: UnitId::new(1),
        pc: 0x100,
    }
}

fn holding(requests: &[StorageRequest]) -> StorageState {
    let mut state = StorageState::default();
    for &request in requests {
        state.apply(StorageChange::DeviceRequested(request));
    }
    state
}

#[test]
fn storage_request_sync_term_lane_vector_golden() {
    let lane = |field, value| contribution(LaneIndex::new(214, 5, field, 0), value);
    let waiting = [
        lane(0, 1),
        lane(1, 4),
        lane(2, 5),
        lane(3, 2),
        lane(4, 8),
        lane(5, 3),
        lane(6, 0x9A_0000),
        lane(7, 77),
        lane(10, 4),
    ]
    .into_iter()
    .fold(0u128, u128::wrapping_add);
    assert_eq!(holding(&[read(5)]).sync_term(), waiting);
    let completed = StorageRequest {
        completion: Some(6),
        ..read(5)
    };
    let status = lane(8, 1).wrapping_add(lane(9, 6));
    assert_eq!(
        holding(&[completed]).sync_term(),
        waiting.wrapping_add(status)
    );
    let ata = StorageRequestKind::Ata {
        block: 0x18,
        data_address: 0x19,
    };
    let ata_buffers = lane(12, 0x18).wrapping_add(lane(13, 0x19));
    for (kind, value, buffers) in [
        (StorageRequestKind::Flush, 1, 0),
        (StorageRequestKind::Write, 2, 0),
        (ata, 3, ata_buffers),
    ] {
        let other = StorageRequest { kind, ..read(5) };
        assert_eq!(
            holding(&[other]).sync_term(),
            waiting.wrapping_add(lane(11, value)).wrapping_add(buffers)
        );
    }
}

#[test]
fn each_storage_request_moves_the_term_until_the_partition_takes_it() {
    let mut state = holding(&[read(0), read(3)]);
    assert_ne!(state.sync_term(), holding(&[read(0)]).sync_term());
    assert_eq!(state.disk_held_tags(), 0b1001);
    for tag in [0, 3] {
        state.apply(StorageChange::DeviceRequestTaken(tag));
    }
    assert_eq!(state, StorageState::default());
    assert_eq!(state.sync_term(), 0);
}
