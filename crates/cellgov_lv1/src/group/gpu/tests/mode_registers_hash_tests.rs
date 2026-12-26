use super::*;
use cellgov_mem::lanes::{contribution, LaneIndex};

#[test]
fn a_mode_registers_sync_term_lane_vector_golden() {
    // Each row: the count, the two bits, and the lanes of the term.
    type Row = (u32, bool, Option<bool>, &'static [(u8, u64)]);
    let rows: [Row; 4] = [
        (0, false, None, &[]),
        (0, false, Some(false), &[(0, 1), (3, 1)]),
        (0, true, Some(true), &[(0, 1), (2, 1), (3, 2)]),
        (3, true, None, &[(0, 1), (1, 3), (2, 1)]),
    ];
    for (count, bit_407570, bit_405018, lanes) in rows {
        let state = GpuState {
            mode_registers: GpuModeRegisters {
                count,
                bit_407570,
                bit_405018,
            },
            ..GpuState::default()
        };
        let expected = lanes.iter().fold(0u128, |sum, &(field, value)| {
            sum.wrapping_add(contribution(LaneIndex::new(228, 0, field, 0), value))
        });
        assert_eq!(state.sync_term(), expected, "{lanes:?}");
    }
}
