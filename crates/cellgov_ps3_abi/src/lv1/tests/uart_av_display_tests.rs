use super::*;
use crate::lv2::uart::PS3AV_CID_AV_GET_MONITOR_INFO;

const DISPLAY: AvDisplay = AvDisplay {
    modes_60: 0x1122_3344,
    native_60: 0x5566_7788,
    chromaticity: [0x101, 0x102, 0x103, 0x104, 0x105, 0x106, 0x107, 0x108],
    gamma: 0x0A0B_0C0D,
    speakers: 0x4F,
    audio: [0xE1, 0xE2, 0xE3, 0xE4],
};

/// A description of `length` bytes that holds each word at its offset, and 0
/// in the other bytes.
fn description(length: usize, words: &[(usize, u32)]) -> Vec<u8> {
    let mut bytes = vec![0; length];
    for &(offset, word) in words {
        bytes[offset..offset + 4].copy_from_slice(&word.to_be_bytes());
    }
    bytes
}

#[test]
fn the_monitor_body_holds_the_fields_of_the_named_output_at_the_offsets_of_lv1() {
    // [OFW-4.93 lv1 a:0x4482EC-0x4483D8] [OFW-4.93 lv1 a:0x4474E0-0x44751C]
    // [OFW-4.93 lv1 a:0x447960-0x447964] [OFW-4.93 lv1 a:0x44866C-0x44867C]
    // [OFW-4.93 lv1 a:0x448824-0x44882C]
    let hdmi = |port: u32| {
        let words = [
            (0x00, port << 24),
            (0x08, 1),
            (0x1C, 0x1122_3344),
            (0x20, 0x5566_7788),
            (0x3C, 0x0100_0000),
            (0x40, 0x0101_0102),
            (0x44, 0x0103_0104),
            (0x48, 0x0105_0106),
            (0x4C, 0x0107_0108),
            (0x50, 0x0A0B_0C0D),
            (0x54, 0x004F_0001),
            (0x58, 0xE1E2_E3E4),
        ];
        description(204, &words)
    };
    // [OFW-4.93 lv1 a:0x447F98-0x448030]
    let multi = |computer_modes, color_spaces| {
        let words = [
            (0x00, 0x1000_0000),
            (0x08, 3),
            (0x1C, u32::MAX),
            (0x24, u32::MAX),
            (0x34, computer_modes),
            (0x3C, color_spaces),
            (0x54, 0x0001_0001),
            (0x58, 0x0102_7F07),
        ];
        description(208, &words)
    };
    for (port, av_multi_outputs, expected) in [
        (0, 1, hdmi(0)),
        (1, 1, hdmi(1)),
        (0x10, 0, multi(0, 0x0001_0100)),
        (0x10, 1, multi(u32::MAX, 0x0101_0100)),
        (0x10, 2, multi(0, 0x0001_0100)),
    ] {
        let hardware = AvHardware {
            hdmi_outputs: 1,
            av_multi_outputs,
            controller_version: 7,
            display: DISPLAY,
        };
        let mut command = vec![2, 5, 0, 8];
        command.extend(PS3AV_CID_AV_GET_MONITOR_INFO.to_be_bytes());
        command.extend([0, port, 0xBE, 0xEF]);
        assert_eq!(
            av_reply_body(AvReplyBody::MonitorInfo, &command, &hardware, 0),
            expected,
            "port {port:#x}, {av_multi_outputs} AV multi outputs"
        );
    }
}
