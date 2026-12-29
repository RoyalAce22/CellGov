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

/// The first value of `sys.hw.config` in the capture
/// `lv1_repository_hw_config`.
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
fn the_init_reply_has_a_body_only_for_event_bit_31() {
    // [OFW-4.93 lv1 a:0x445DB4-0x445DE0]
    let shell = PS3AV_EVENT_BIT_UNPLUGGED | PS3AV_EVENT_BIT_PLUGGED;
    for (events, body) in [
        (0, &[][..]),
        (shell, &[][..]),
        (PS3AV_EVENT_BIT_UNK, &[0, 0, 0, 0xFF][..]),
        (PS3AV_EVENT_BIT_UNK | shell, &[0, 0, 0, 0xFF][..]),
    ] {
        let mut command = vec![2, 5, 0, 8, 0, 0, 0, 1];
        command.extend_from_slice(&events.to_be_bytes());
        assert_eq!(
            av_reply_body(AvReplyBody::InitData, &command, &HARDWARE, 0),
            body,
            "{events:#x}"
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
fn each_answered_command_has_the_length_of_its_handler_and_one_row_in_order() {
    // Each length is the `li r3` of the command's length function
    // [OFW-4.93 lv1 a:0x445CA4] [OFW-4.93 lv1 a:0x4459B0]
    // [OFW-4.93 lv1 a:0x445B3C] [OFW-4.93 lv1 a:0x449A38]
    // [OFW-4.93 lv1 a:0x43AAFC] [OFW-4.93 lv1 a:0x43AB28]
    // [OFW-4.93 lv1 a:0x43AB48] [OFW-4.93 lv1 a:0x446040]
    // [OFW-4.93 lv1 a:0x447F5C] [OFW-4.93 lv1 a:0x444374]
    // [OFW-4.93 lv1 a:0x445E44] [OFW-4.93 lv1 a:0x43AB10]
    // [OFW-4.93 lv1 a:0x43AB18] [OFW-4.93 lv1 a:0x43AB70].
    // These handlers send a message to the HDMI controller and return 1:
    // - that of 4, for an HDMI output [OFW-4.93 lv1 a:0x4488D8-0x448908];
    // - that of 0x10004, only for two video modes, which CellGov refuses
    //   [OFW-4.93 lv1 a:0x4445BC-0x4445E8];
    // - that of 0x20004, for each packet type when the version of the
    //   controller is above 6 [OFW-4.93 lv1 a:0x446210-0x44627C]
    //   [OFW-4.93 lv1 a:0x44630C-0x446314];
    // - that of 0x40001, for each mode [OFW-4.93 lv1 a:0x445FC8-0x445FDC].
    let lengths: Vec<(u32, usize, bool)> = GAME_OS_AV_COMMANDS
        .iter()
        .map(|row| (row.command, row.bytes, row.waits))
        .collect();
    assert_eq!(
        lengths,
        [
            (0x1, 12, false),
            (0x3, 8, false),
            (0x4, 12, true),
            (0x6, 12, false),
            (0x1_0004, 12, false),
            (0x2_0004, 44, true),
            (0x4_0001, 12, true),
            (0xA_0002, 8, false),
            (0x100_0001, 8, false),
            (0x100_0003, 24, false),
            (0x100_0004, 20, false),
            (0x100_0006, 8, false),
            (0x200_0001, 8, false),
            (0x200_0007, 28, false),
        ]
    );
    for row in GAME_OS_AV_COMMANDS {
        assert!(AV_HANDLED_COMMANDS.contains(&row.command), "{row:?}");
        assert_eq!(game_os_av_command("4.93", row.command), Some(row));
    }
    assert_eq!(game_os_av_command("4.92", PS3AV_CID_AV_INIT), None);
    assert!(AV_HANDLED_COMMANDS.is_sorted_by(|a, b| a < b));
}
