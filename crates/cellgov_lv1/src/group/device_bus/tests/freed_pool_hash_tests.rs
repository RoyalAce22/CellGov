use super::*;
use cellgov_mem::lanes::{contribution, LaneIndex};

const DEVICE_1: OpenDevice = OpenDevice { bus: 1, device: 1 };
const DEVICE_2: OpenDevice = OpenDevice { bus: 1, device: 2 };

fn region(device: OpenDevice, address: u64) -> DmaRegion {
    DmaRegion {
        bus: device.bus,
        device: device.device,
        address,
        size: 0x4_0000,
        page_shift: 16,
    }
}

/// The region that the partition keeps of each device.
const KEPT: u64 = 0xC000_0000;

/// The region that lv1 frees of each device.
const FREED: u64 = 0xC004_0000;

/// The state after the partition opened each of `devices` and allocated
/// the kept region of each.
fn kept(devices: &[OpenDevice]) -> DeviceBusState {
    let mut state = DeviceBusState::default();
    for &device in devices {
        state.apply(DeviceBusChange::Opened(device));
        state.apply(DeviceBusChange::DmaRegionAllocated(region(device, KEPT)));
    }
    state
}

/// The state after the partition opened each of `devices`, allocated two
/// regions of each and freed the second region of each.
fn freed(devices: &[OpenDevice]) -> DeviceBusState {
    let mut state = DeviceBusState::default();
    for &device in devices {
        state.apply(DeviceBusChange::Opened(device));
        state.apply(DeviceBusChange::DmaRegionAllocated(region(device, KEPT)));
        state.apply(DeviceBusChange::DmaRegionAllocated(region(device, FREED)));
        state.apply(DeviceBusChange::DmaRegionFreed(region(device, FREED)));
    }
    state
}

/// The list holds every nonzero lane of the record of a state whose frees
/// left devices 2 and 1 a region each, in that order.
#[test]
fn freed_pool_sync_term_lane_vector_golden() {
    let lane = |object, field, value| contribution(LaneIndex::new(185, object, field, 0), value);
    let sum = [
        lane(0, 0, 1),
        lane(0, 1, 1),
        lane(0, 2, 1),
        lane(1, 0, 1),
        lane(1, 1, 1),
        lane(1, 2, 2),
    ]
    .into_iter()
    .fold(0u128, u128::wrapping_add);
    let state = freed(&[DEVICE_2, DEVICE_1]);
    assert_eq!(state.dma_regions().count(), 2);
    assert_eq!(
        state.freed_pools().collect::<Vec<_>>(),
        [DEVICE_1, DEVICE_2]
    );
    assert_eq!(
        state.sync_term(),
        kept(&[DEVICE_2, DEVICE_1]).sync_term().wrapping_add(sum)
    );
}

#[test]
fn a_close_clears_the_record_and_leaves_no_term() {
    let mut state = freed(&[DEVICE_1]);
    assert!(state.pool_freed(DEVICE_1));
    state.apply(DeviceBusChange::Closed(DEVICE_1));
    assert_eq!(state.freed_pools().count(), 0);
    assert_eq!(state, DeviceBusState::default());
    assert_eq!(state.sync_term(), 0);
}

#[test]
fn a_free_of_the_last_region_clears_the_record() {
    let mut state = freed(&[DEVICE_1, DEVICE_2]);
    state.apply(DeviceBusChange::DmaRegionFreed(region(DEVICE_1, KEPT)));
    assert_eq!(state.freed_pools().collect::<Vec<_>>(), [DEVICE_2]);
    assert!(!state.pool_freed(DEVICE_1));
}
