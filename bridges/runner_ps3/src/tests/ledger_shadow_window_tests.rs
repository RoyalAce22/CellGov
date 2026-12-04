//! The committed stop list's row for the kernel's window on the logical
//! SPE shadow pages.

use super::stop_row_support::assert_stop_row;
use super::*;

#[test]
fn the_committed_stop_list_refuses_the_logical_spe_shadow_page_window() {
    let window = StopRange {
        space: Space::Lv2,
        first: 0x8000_0000_d000_0000,
        last: 0x8000_0000_d00f_ffff,
        status: Status::Suspected,
    };
    assert_stop_row(
        1,
        window,
        &[
            ("the window's first page", 0x8000_0000_d000_0000, false),
            ("the page the crash read", 0x8000_0000_d00f_f000, false),
            ("the crash's word at 0xF00", 0x8000_0000_d00f_fe00, false),
            ("the page after the window", 0x8000_0000_d010_0000, true),
            ("the page before the window", 0x8000_0000_cfff_fe00, true),
        ],
    );
}
