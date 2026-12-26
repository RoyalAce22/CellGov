use super::*;

#[test]
fn a_flip_timer_runs_for_two_lines_at_50_frames_in_a_second() {
    // 79800000 / (1124 * 50) is 1419.9, and lv1 divides whole numbers.
    assert_eq!(GPU_FLIP_TIMER_TIME_BASE, 2 * 1419);
}
