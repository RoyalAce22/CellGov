use super::stop_row_support::assert_stop_row;
use super::*;

type AreaCase = (&'static str, u64, bool);

#[test]
fn the_committed_stop_list_refuses_the_kernel_s_large_page_areas() {
    let rows: &[(usize, u64, u64, Status, &[AreaCase])] = &[
        (
            2,
            0x8000_0003_0000_0000,
            0x8000_0003_ffff_ffff,
            Status::Suspected,
            &[
                ("the area's first page", 0x8000_0003_0000_0000, false),
                ("the page the crash read", 0x8000_0003_0007_b200, false),
                ("the area's last page", 0x8000_0003_ffff_fe00, false),
                ("the page after the area", 0x8000_0004_0000_0000, true),
            ],
        ),
        (
            3,
            0x8000_0002_0000_0000,
            0x8000_0002_ffff_ffff,
            Status::Confirmed,
            &[
                ("the area's first page", 0x8000_0002_0000_0000, false),
                ("the page the crash read", 0x8000_0002_0008_b000, false),
                ("the area's last page", 0x8000_0002_ffff_fe00, false),
                ("the page before the area", 0x8000_0001_ffff_fe00, true),
            ],
        ),
    ];
    for (index, first, last, status, cases) in rows {
        let area = StopRange {
            space: Space::Lv2,
            first: *first,
            last: *last,
            status: *status,
        };
        assert_stop_row(*index, area, cases);
    }
}
