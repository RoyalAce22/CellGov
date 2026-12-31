use super::*;
use crate::lv1::network::{
    WAKE_ADDRESS_ABSENT_R3, WAKE_ADDRESS_HELD_R3, WAKE_LIST_FULL_R3, WAKE_PACKET_NONE_R3,
};

const SWITCH: PortFlags = PortFlags {
    port_switch: 1,
    ..CONSOLE_PORT_FLAGS
};

const WIRELESS: PortFlags = PortFlags {
    wireless: 1,
    ..CONSOLE_PORT_FLAGS
};

/// - The requests: [OFW-4.93 lv1 a:0x244FC0] loads -3 and
///   [OFW-4.93 lv1 a:0x244BE8] loads -16.
/// - The wake selectors: [OFW-4.93 lv1 a:0x244954] loads -6,
///   [OFW-4.93 lv1 a:0x244A38] loads -7 and
///   [OFW-4.93 lv1 a:0x2445BC] loads -10.
#[test]
fn each_request_status_is_the_low_word_of_its_lv1_status() {
    let cases = [
        (
            "NET_CONTROL_ILLEGAL_INPUT_R3",
            NET_CONTROL_ILLEGAL_INPUT_R3,
            0xFFFF_FFEF,
        ),
        (
            "NET_CONTROL_NO_DATA_R3",
            NET_CONTROL_NO_DATA_R3,
            0xFFFF_FFFA,
        ),
        (
            "NET_CONTROL_NO_PRIVILEGE_R3",
            NET_CONTROL_NO_PRIVILEGE_R3,
            0xFFFF_FFFD,
        ),
        (
            "NET_CONTROL_UNSUPPORTED_R3",
            NET_CONTROL_UNSUPPORTED_R3,
            0xFFFF_FFF0,
        ),
        (
            "WAKE_ADDRESS_ABSENT_R3",
            WAKE_ADDRESS_ABSENT_R3,
            0xFFFF_FFFA,
        ),
        ("WAKE_ADDRESS_HELD_R3", WAKE_ADDRESS_HELD_R3, 0xFFFF_FFF9),
        ("WAKE_LIST_FULL_R3", WAKE_LIST_FULL_R3, 0xFFFF_FFFE),
        ("WAKE_PACKET_NONE_R3", WAKE_PACKET_NONE_R3, 0xFFFF_FFF6),
    ];
    assert_eq!(cases.len(), 8);
    for (name, status, r3) in cases {
        assert_eq!(status, r3, "{name}");
    }
}

#[test]
fn the_privilege_is_the_bit_of_the_mask_at_the_partition_id() {
    // The shift gives 0 for an amount of 64 to 127, and the check keeps
    // the low bit [OFW-4.93 lv1 a:0x309854-0x309860].
    let cases = [
        (0, 4, false),
        (1, 4, false),
        (2, 4, true),
        (2, !4, false),
        (3, 4, false),
        (63, 1 << 63, true),
        (64, u64::MAX, false),
    ];
    assert_eq!(cases.len(), 7);
    for (partition, mask, privileged) in cases {
        assert_eq!(
            net_control_privileged(partition, mask),
            privileged,
            "partition {partition} mask {mask:#x}"
        );
    }
}

/// - [OFW-4.93 lv1 a:0x244D94] keeps the low word of the port.
/// - [OFW-4.93 lv1 a:0x243B6C-0x243BB8] checks the port.
/// - [OFW-4.93 lv1 a:0x23FC04-0x23FD3C] checks the mode, with all 64 bits.
#[test]
fn a_negotiation_mode_needs_a_settable_port_and_a_listed_mode() {
    let illegal = Some(0xFFFF_FFEF);
    let cases = [
        (0, 0, CONSOLE_PORT_FLAGS, illegal),
        (1, 0, CONSOLE_PORT_FLAGS, illegal),
        (2, 1, CONSOLE_PORT_FLAGS, illegal),
        (2, 0x40, CONSOLE_PORT_FLAGS, illegal),
        (2, 0x43, CONSOLE_PORT_FLAGS, illegal),
        (2, (1 << 32) | 4, CONSOLE_PORT_FLAGS, illegal),
        (3, 0, CONSOLE_PORT_FLAGS, illegal),
        ((1 << 32) | 2, 0, CONSOLE_PORT_FLAGS, Some(0)),
        (u64::MAX, 0, CONSOLE_PORT_FLAGS, illegal),
        (0, 0, SWITCH, illegal),
        (2, 0, SWITCH, None),
        (2, 0, WIRELESS, None),
    ];
    assert_eq!(cases.len(), 12);
    for (port, mode, flags, r3) in cases {
        assert_eq!(
            net_control_negotiation_r3(port, mode, flags),
            r3,
            "port {port:#x} mode {mode:#x} {flags:?}"
        );
    }
    // The jump table [OFW-4.93 lv1 a:0x23FC30-0x23FD38] leads these modes
    // to a register write.
    let passed: Vec<u64> = (0..=0x100)
        .filter(|&mode| net_control_negotiation_r3(2, mode, CONSOLE_PORT_FLAGS) == Some(0))
        .collect();
    assert_eq!(passed, [0, 4, 0x10, 0x12, 0x20, 0x22, 0x42]);
}

/// - [OFW-4.93 lv1 a:0x23E5A8-0x23E5E0] and
///   [OFW-4.93 lv1 a:0x23E604-0x23E60C] store -1 for two words of 0.
/// - [OFW-4.93 lv1 a:0x244B78-0x244BA8] and
///   [OFW-4.93 lv1 a:0x2450C0-0x2450D0] fail the request.
#[test]
fn the_channel_words_are_absent_only_when_both_are_0_or_all_ones() {
    let absent = ChannelAnswer::Failed(0xFFFF_FFFA);
    let unsupported = ChannelAnswer::Failed(0xFFFF_FFF0);
    let both = PortFlags {
        wireless: 1,
        ..SWITCH
    };
    let cases = [
        ([0, 0], CONSOLE_PORT_FLAGS, absent),
        ([u64::MAX; 2], CONSOLE_PORT_FLAGS, absent),
        ([0, 5], CONSOLE_PORT_FLAGS, ChannelAnswer::Words([0, 5])),
        ([5, 0], CONSOLE_PORT_FLAGS, ChannelAnswer::Words([5, 0])),
        (
            [u64::MAX, 0],
            CONSOLE_PORT_FLAGS,
            ChannelAnswer::Words([u64::MAX, 0]),
        ),
        (
            [0, u64::MAX],
            CONSOLE_PORT_FLAGS,
            ChannelAnswer::Words([0, u64::MAX]),
        ),
        ([5, 6], SWITCH, unsupported),
        ([0, 0], SWITCH, unsupported),
        ([5, 6], both, ChannelAnswer::Words([5, 6])),
        ([5, 6], WIRELESS, ChannelAnswer::Words([5, 6])),
    ];
    assert_eq!(cases.len(), 10);
    for (words, flags, answer) in cases {
        assert_eq!(
            net_control_channels(words, flags),
            answer,
            "{words:x?} {flags:?}"
        );
    }
}

/// - [OFW-4.93 lv1 a:0x3AC448-0x3AC468] tests bits 31:10.
/// - [OFW-4.93 lv1 a:0x3AC4A4-0x3AC4CC] tests bits 9:4.
#[test]
fn init_makes_a_port_object_only_for_the_transceivers_that_it_lists() {
    let mut listed = Vec::new();
    for model in 0..64_u32 {
        let identifier = 0x0141_0C00 | model << 4;
        assert_eq!(
            transceiver_has_port_object(identifier),
            transceiver_has_port_object(identifier | 0xF),
            "{identifier:#x}"
        );
        if transceiver_has_port_object(identifier) {
            listed.push(identifier);
        }
        assert!(transceiver_has_port_object(0x0143_BC00 | model << 4));
        assert!(!transceiver_has_port_object(0x0141_0800 | model << 4));
    }
    assert_eq!(listed, [0x0141_0DD0, 0x0141_0E40, 0x0141_0E80, 0x0141_0E90]);
}

/// [OFW-4.93 lv1 a:0x244FD0-0x244FE8] compares all 64 bits of r6.
#[test]
fn the_receive_mode_passes_0_and_2_and_has_no_mode_1() {
    let cases = [
        (0, 0),
        (1, 0xFFFF_FFEC),
        (2, 0),
        (3, 0xFFFF_FFEF),
        (1 << 32, 0xFFFF_FFEF),
    ];
    assert_eq!(cases.len(), 5);
    for (mode, r3) in cases {
        assert_eq!(net_control_receive_mode_r3(mode), r3, "mode {mode:#x}");
    }
}
