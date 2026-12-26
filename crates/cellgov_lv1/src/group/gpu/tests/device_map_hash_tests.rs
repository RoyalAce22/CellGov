use super::*;
use cellgov_mem::lanes::{contribution, LaneIndex};

#[test]
fn a_mapped_device_sync_term_lane_vector_golden() {
    let mut state = GpuState::default();
    state.apply(GpuChange::DeviceMapped {
        device: 8,
        region: GpuDeviceRegion {
            lpar_address: 0x3000_0005_5000,
        },
    });
    let lane = |field, value| contribution(LaneIndex::new(225, 8, field, 0), value);
    assert_eq!(
        state.sync_term(),
        lane(0, 1).wrapping_add(lane(1, 0x3000_0005_5000))
    );
    state.apply(GpuChange::DeviceUnmapped { device: 8 });
    assert_eq!(state.sync_term(), 0);
}
