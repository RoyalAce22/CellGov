use super::*;
use crate::lv1::capture_support::captured_node;
use crate::lv1::repository::HW_CONFIG_CAPTURE;
use crate::lv2::uart::{
    PS3AV_CID_AV_INIT, PS3AV_EVENT_BIT_PLUGGED, PS3AV_EVENT_BIT_UNK, PS3AV_EVENT_BIT_UNPLUGGED,
};

const HARDWARE: AvHardware = AvHardware {
    hdmi_outputs: 1,
    av_multi_outputs: 1,
    controller_version: 7,
    display: AvDisplay {
        modes_60: 0,
        native_60: 0,
        chromaticity: [0; 8],
        gamma: 0,
        speakers: 0,
        audio: [0; 4],
    },
};

fn captured_hw_config() -> u64 {
    let row = captured_node(HW_CONFIG_CAPTURE);
    u64::from_str_radix(row[9].trim_start_matches("0x"), 16).expect("a hexadecimal v1")
}

#[test]
fn a_command_header_reads_as_the_version_the_length_plus_4_and_the_id() {
    // [OFW-4.93 lv1 a:0x43A5C4-0x43A5C8] [OFW-4.93 lv1 a:0x43A5F8-0x43A608]
    let bytes = [0x02, 0x05, 0x01, 0x08, 0x02, 0x00, 0x00, 0x01, 0xEE];
    let header = AvCommandHeader {
        version: 0x205,
        bytes: 0x10C,
        command: 0x0200_0001,
    };
    for (length, expected) in [(7, None), (8, Some(header)), (9, Some(header))] {
        assert_eq!(
            AvCommandHeader::read(&bytes[..length]),
            expected,
            "{length} bytes"
        );
    }
}

#[test]
fn a_reply_holds_the_version_the_length_the_marked_id_the_status_and_the_body() {
    // [OFW-4.93 lv1 a:0x43A98C-0x43A9BC]
    for (id, status, body, reply) in [
        (
            1,
            0x0A,
            &[0, 0, 0, 0xFF][..],
            &[2, 5, 0, 12, 0x80, 0, 0, 1, 0, 0, 0, 0x0A, 0, 0, 0, 0xFF][..],
        ),
        (
            0x0100_0001,
            0,
            &[][..],
            &[2, 5, 0, 8, 0x81, 0, 0, 1, 0, 0, 0, 0][..],
        ),
    ] {
        assert_eq!(av_reply(id, status, body), reply, "{id:#010x}");
    }
}

#[test]
fn the_init_data_is_0_only_for_a_clear_bit_61_and_a_set_bit_8() {
    // [OFW-4.93 lv1 a:0x450710-0x450734]
    for (hw_config, data) in [
        (0, 0xFF),
        (1 << 8, 0),
        (1 << 61, 0xFF),
        (1 << 61 | 1 << 8, 0xFF),
        (u64::MAX, 0xFF),
        (u64::MAX ^ 1 << 61, 0),
        (captured_hw_config(), 0xFF),
    ] {
        assert_eq!(av_init_data(hw_config), data, "{hw_config:#x}");
    }
}

#[test]
fn the_init_reply_holds_the_word_of_hw_config_only_for_event_bit_31() {
    // [OFW-4.93 lv1 a:0x445DB4-0x445E0C] [OFW-4.93 lv1 a:0x450710-0x450734]
    let shell = PS3AV_EVENT_BIT_UNPLUGGED | PS3AV_EVENT_BIT_PLUGGED;
    for (events, hw_config, body) in [
        (0, 0, &[][..]),
        (shell, 0, &[][..]),
        (shell, 1 << 8, &[][..]),
        (PS3AV_EVENT_BIT_UNK, 0, &[0, 0, 0, 0xFF][..]),
        (PS3AV_EVENT_BIT_UNK, 1 << 8, &[0, 0, 0, 0][..]),
        (PS3AV_EVENT_BIT_UNK | shell, 0, &[0, 0, 0, 0xFF][..]),
    ] {
        let mut command = vec![2, 5, 0, 8, 0, 0, 0, 1];
        command.extend_from_slice(&events.to_be_bytes());
        assert_eq!(
            av_reply_body(AvReplyBody::InitData, &command, &HARDWARE, hw_config),
            body,
            "{events:#x} {hw_config:#x}"
        );
    }
}

#[test]
fn the_connector_and_cec_bodies_follow_the_hardware() {
    // [OFW-4.93 lv1 a:0x445AD4-0x445B1C] [OFW-4.93 lv1 a:0x449B54-0x449B6C]
    let cases = [
        ((0, 0, 0), [0, 0, 0, 0, 0, 1, 0, 0], [0, 0, 0, 0]),
        ((1, 1, 7), [0, 1, 0, 1, 0, 1, 0, 0], [0, 0, 0, 0]),
        ((2, 0, 8), [0, 1, 0, 0, 0, 1, 0, 1], [0, 0, 0, 1]),
        ((0, 3, 0xFF), [0, 0, 0, 1, 0, 1, 0, 1], [0, 0, 0, 1]),
    ];
    for ((hdmi, multi, version), connectors, cec) in cases {
        let hardware = AvHardware {
            hdmi_outputs: hdmi,
            av_multi_outputs: multi,
            controller_version: version,
            display: HARDWARE.display,
        };
        let body = |body| av_reply_body(body, &[], &hardware, 0);
        assert_eq!(body(AvReplyBody::Connectors), connectors, "{hardware:?}");
        assert_eq!(body(AvReplyBody::CecConfig), cec, "{hardware:?}");
        assert_eq!(body(AvReplyBody::Zero), [0; 4], "{hardware:?}");
        assert!(body(AvReplyBody::Empty).is_empty(), "{hardware:?}");
    }
}

#[test]
fn an_empty_vector_list_names_the_port_and_only_two_bodies_leave_bytes_unset() {
    // [OFW-4.93 lv1 a:0x447010-0x447048] [OFW-4.93 lv1 a:0x446FC0-0x447048]
    // [OFW-4.93 lv1 a:0x4471CC-0x4471E8] [OFW-4.93 lv1 a:0x44802C]
    let command = |port: u8| [2, 5, 0, 8, 0, 0, 0, 5, 0, port, 0, 0];
    assert_eq!(
        av_reply_body(AvReplyBody::EmptyBksvList, &command(1), &HARDWARE, 0),
        [0, 1, 0, 0, 0, 0, 0, 0]
    );
    // A reply has 12 bytes before its body.
    assert_eq!(
        av_reply_unset(AvReplyBody::EmptyBksvList, &command(1)),
        14..16
    );
    assert_eq!(
        av_reply_unset(AvReplyBody::MonitorInfo, &command(0x10)),
        216..220
    );
    for (body, port) in [
        (AvReplyBody::MonitorInfo, 0),
        (AvReplyBody::MonitorInfo, 1),
        (AvReplyBody::Empty, 0x10),
        (AvReplyBody::InitData, 0x10),
        (AvReplyBody::Connectors, 0x10),
        (AvReplyBody::CecConfig, 0x10),
        (AvReplyBody::Zero, 0x10),
    ] {
        let unset = av_reply_unset(body, &command(port));
        assert!(unset.is_empty(), "{body:?} {port:#x} {unset:?}");
    }
}

#[test]
fn each_answered_command_has_its_length_body_and_wait_and_each_handled_id_is_listed() {
    use AvReplyBody::{CecConfig, Connectors, Empty, EmptyBksvList, InitData, MonitorInfo, Zero};
    // Each row of `GAME_OS_AV_COMMANDS` cites its length, its wait and its
    // body. The handler of command 4 sends to the HDMI controller only for an
    // HDMI output [OFW-4.93 lv1 a:0x4488D8-0x448908].
    let rows: Vec<(u32, Option<usize>, bool, AvReplyBody)> = GAME_OS_AV_COMMANDS
        .iter()
        .map(|row| (row.command, row.bytes, row.waits, row.body))
        .collect();
    assert_eq!(
        rows,
        [
            (0x1, Some(12), false, InitData),
            (0x3, Some(8), false, Connectors),
            (0x4, Some(12), true, MonitorInfo),
            (0x5, Some(12), true, EmptyBksvList),
            (0x6, Some(12), false, Empty),
            (0x1_0004, Some(12), false, Empty),
            (0x2_0002, Some(12), true, Empty),
            (0x2_0004, Some(44), true, Empty),
            (0x3_0001, Some(12), false, Empty),
            (0x3_0003, Some(16), false, Empty),
            (0x4_0001, Some(12), true, Empty),
            (0xA_0002, Some(8), false, CecConfig),
            (0x100_0001, Some(8), false, Empty),
            (0x100_0003, Some(24), false, Empty),
            (0x100_0004, Some(20), false, Empty),
            (0x100_0006, Some(8), false, Zero),
            (0x200_0001, Some(8), false, Empty),
            (0x200_0003, None, false, Empty),
            (0x200_0004, Some(12), false, Empty),
            (0x200_0005, Some(12), false, Empty),
            (0x200_0007, Some(28), false, Empty),
            (0x400_0001, None, true, Empty),
        ]
    );
    // Each id for which the AV manager's selector gives a class
    // [OFW-4.93 lv1 a:0x43F1A0-0x43F594].
    assert_eq!(
        AV_HANDLED_COMMANDS,
        [
            0x1, 0x2, 0x3, 0x4, 0x5, 0x6, 0x7, 0x9, 0xA, 0xB, 0xC, 0xD, 0xE, 0x1_0002, 0x1_0003,
            0x1_0004, 0x1_0005, 0x1_0006, 0x2_0002, 0x2_0003, 0x2_0004, 0x3_0001, 0x3_0003,
            0x3_0004, 0x3_0005, 0x3_0006, 0x3_0007, 0x4_0001, 0xA_0001, 0xA_0002, 0xA_0003,
            0xA_0004, 0xA_0005, 0xA_0006, 0x100_0001, 0x100_0003, 0x100_0004, 0x100_0005,
            0x100_0006, 0x100_0009, 0x100_000A, 0x100_000B, 0x100_000C, 0x200_0001, 0x200_0002,
            0x200_0003, 0x200_0004, 0x200_0005, 0x200_0006, 0x200_0007, 0x400_0001,
        ]
    );
    for row in GAME_OS_AV_COMMANDS {
        assert!(AV_HANDLED_COMMANDS.contains(&row.command), "{row:?}");
        assert_eq!(game_os_av_command("4.93", row.command), Some(row));
    }
    assert_eq!(game_os_av_command("4.92", PS3AV_CID_AV_INIT), None);
    assert!(AV_HANDLED_COMMANDS.is_sorted_by(|a, b| a < b));
}
