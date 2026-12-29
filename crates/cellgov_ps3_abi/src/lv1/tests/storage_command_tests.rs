use super::*;
use crate::lv1::disk_command::disk_command_accepted;

/// The device of a row, its dispatcher's test of an id, the last id the row
/// asks, and the ids the dispatcher accepts.
type MaskRow = (&'static str, fn(u32) -> bool, u32, &'static [u32]);

#[test]
fn the_dispatcher_accepts_exactly_the_ids_of_its_mask() {
    let rows: [MaskRow; 2] = [
        // [OFW-4.93 lv1 a:0x26F75C-0x26F788]
        (
            "disk",
            disk_command_accepted,
            0x40,
            &[
                2, 0x10, 0x1B, 0x1C, 0x21, 0x22, 0x23, 0x25, 0x26, 0x27, 0x28, 0x31, 0x32, 0x33,
            ],
        ),
        // [OFW-4.93 lv1 a:0x272C84-0x272CA8] The dispatcher builds the mask `0x0001_02D2_1E1B_0006`.
        // [OFW-4.93 lv1 a:0x272C7C] The dispatcher refuses an ID above `0x30`.
        (
            "drive",
            command_accepted,
            0xFF,
            &[1, 2, 16, 17, 19, 20, 25, 26, 27, 28, 33, 36, 38, 39, 41, 48],
        ),
    ];
    for (device, accepts, last, expected) in rows {
        let accepted: Vec<u32> = (0..=last).filter(|&id| accepts(id)).collect();
        assert_eq!(accepted, expected, "{device}");
    }
    assert!(command_accepted(CONTROLLER_QUERY_COMMAND));
    assert!(!command_accepted(u32::MAX));
}
