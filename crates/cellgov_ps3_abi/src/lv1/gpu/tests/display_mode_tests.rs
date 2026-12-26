use super::*;

const fn clock(multipliers: [u8; 2], divisors: [u8; 2], shift: u8) -> GpuPixelClock {
    GpuPixelClock {
        multipliers,
        divisors,
        shift,
    }
}

/// Each row of the table that has dividers, with its clock in 1/1000 MHz
/// [OFW-4.93 lv1 a:0x46B140-0x46B19F].
const CLOCK_ROWS: [(GpuPixelClock, u64); 8] = [
    (clock([0x32, 0x14], [0x0D, 0x07], 3), 74_175),
    (clock([0x32, 0x14], [0x0D, 0x07], 2), 148_350),
    (clock([0x09, 0x16], [0x02, 0x09], 3), 74_250),
    (clock([0x09, 0x16], [0x02, 0x09], 2), 148_500),
    (clock([0x35, 0x10], [0x0C, 0x06], 3), 79_500),
    (clock([0x0E, 0x10], [0x04, 0x07], 2), 108_000),
    (clock([0x16, 0x0E], [0x09, 0x03], 2), 154_000),
    (clock([0x08, 0x13], [0x02, 0x06], 3), 85_500),
];

#[test]
fn the_dividers_of_each_clock_row_give_the_clock_that_the_row_names() {
    for (row, (clock, khz)) in CLOCK_ROWS.into_iter().enumerate() {
        let (hz, divisor) = clock.hz();
        let mhz_1000 = hz as f64 / divisor as f64 / 1000.0;
        // The table rounds 74.1758 and 148.3516 MHz.
        assert!((mhz_1000 - khz as f64).abs() < 2.0, "row {row}: {mhz_1000}");
    }
}

/// - [OFW-4.93 lv1 a:0x46AA98-0x46AB07] holds the totals of 1280x720.
/// - [OFW-4.93 lv1 a:0x46AB08-0x46AB77] holds the totals of 1920x1080.
/// - [OFW-4.93 lv1 a:0x46ABE8-0x46AC1F] holds the totals of 1280x768.
#[test]
fn the_television_modes_at_one_rate_have_one_period() {
    let mode = |line_pixels, frame_lines, clock| GpuVideoMode {
        line_pixels,
        frame_lines,
        clock,
    };
    let [(ntsc_720, _), (ntsc_1080, _), (pal_720, _), (pal_1080, _), (vesa, _), ..] = CLOCK_ROWS;
    let rows = [
        (mode(1650, 750, ntsc_720), Some(1_331_330)),
        (mode(2200, 1125, ntsc_1080), Some(1_331_330)),
        (mode(1980, 750, pal_720), Some(1_596_000)),
        (mode(2640, 1125, pal_1080), Some(1_596_000)),
        (mode(1664, 798, vesa), None),
    ];
    for (mode, period) in rows {
        assert_eq!(mode.period_time_base(), period, "{mode:?}");
    }
    assert_eq!(GPU_VIDEO_MODE_1080P, rows[1].0);
}
