use super::stop_row_support::assert_stop_row;
use super::*;

#[test]
fn the_committed_stop_list_refuses_the_kernel_s_1_mb_page_area() {
    let area = StopRange {
        space: Space::Lv2,
        first: 0x8000_0003_0000_0000,
        last: 0x8000_0003_ffff_ffff,
        status: Status::Suspected,
    };
    assert_stop_row(
        2,
        area,
        &[
            ("the area's first page", 0x8000_0003_0000_0000, false),
            ("the page the crash read", 0x8000_0003_0007_b200, false),
            ("the area's last page", 0x8000_0003_ffff_fe00, false),
            ("the page before the area", 0x8000_0002_ffff_fe00, true),
            ("the page after the area", 0x8000_0004_0000_0000, true),
        ],
    );
}
