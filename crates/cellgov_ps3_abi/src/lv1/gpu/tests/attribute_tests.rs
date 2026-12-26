use super::*;

/// [OFW-4.93 lv1 a:0x210DD8-0x210DF4] and
/// [OFW-4.93 lv1 a:0x210F68-0x210F84] test the numbers from 0x106 up;
/// [OFW-4.93 lv1 a:0x21105C-0x211070] tests the numbers from 2 to 0x105.
#[test]
fn the_operations_that_need_no_context_are_the_handler_s_ranges() {
    let without: Vec<u32> = (0..0x1000)
        .filter(|&operation| gpu_attribute_needs_no_context(operation))
        .collect();
    assert_eq!(
        without,
        [2, 3, 0x100, 0x101, 0x106, 0x107, 0x108, 0x109, 0x10C, 0x500, 0x501]
    );
}

/// [OFW-4.93 lv1 a:0x2163D8-0x216400] tests the format against the mask
/// 7552.
#[test]
fn the_compressed_tile_formats_are_the_bits_of_the_handler_s_mask() {
    for format in 0..16 {
        for other_bits in [0, 0xC3FF_FFFF] {
            assert_eq!(
                gpu_tile_is_compressed((format << 26) | other_bits),
                7552 >> format & 1 != 0,
                "format {format} other bits {other_bits:#x}"
            );
        }
    }
}

/// [OFW-4.93 lv1 a:0x224474-0x224490] merges the halves;
/// [OFW-4.93 lv1 a:0x224548] shifts a nonzero y.
#[test]
fn a_cursor_position_packs_y_over_x_and_moves_row_0_to_row_1() {
    let cases = [
        (0, 0, 0x0001_0000),
        (0x2_0005, 0, 0x0001_0005),
        (640, 360, 0x0168_0280),
        (0xFFFF, 0x1_0000, 0x0000_FFFF),
        (0, 0xFFFF_FFFF, 0xFFFF_0000),
    ];
    for (x, y, word) in cases {
        assert_eq!(gpu_cursor_position(x, y), word, "x {x:#x} y {y:#x}");
    }
}

/// [OFW-4.93 lv1 a:0x210E80-0x210E88] and
/// [OFW-4.93 lv1 a:0x210FB8-0x210FC0] load the two words.
#[test]
fn the_two_failure_r3_values_are_the_handler_s_constants() {
    assert_eq!(GPU_CONTEXT_ATTRIBUTE_R3, 0xFFFF_FFEF);
    assert_eq!(GPU_CONTEXT_ATTRIBUTE_UNKNOWN_R3, 0xFFFF_FFEC);
}
