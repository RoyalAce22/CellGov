use super::*;

/// The methods that lv1 takes as a flip [OFW-4.93 lv1 a:0x221D34-0x222208].
#[test]
fn a_flip_method_names_its_operation_and_head() {
    let rows = [
        (0x000, None),
        (0x91C, None),
        (0x920, Some((0x102, 0))),
        (0x922, None),
        (0x924, Some((0x102, 1))),
        (0x928, None),
        (0x93C, None),
        (0x940, Some((0x103, 0))),
        (0x944, Some((0x103, 1))),
        (0x95C, Some((0x103, 7))),
        (0x95E, None),
        (0x960, None),
        (0x1920, Some((0x102, 0))),
        (0x195C, Some((0x103, 7))),
        (0x1FFC, None),
    ];
    for (method, flip) in rows {
        assert_eq!(gpu_flip_method(method), flip, "{method:#x}");
    }
}

#[test]
fn a_flip_timer_runs_for_two_lines_at_50_frames_in_a_second() {
    // 79800000 / (1124 * 50) is 1419.9, and lv1 divides whole numbers.
    assert_eq!(GPU_FLIP_TIMER_TIME_BASE, 2 * 1419);
}
