use super::*;
use crate::lv1::network::CONSOLE_PORT_FLAGS;
use crate::lv1::repository::NODES;

const R5: u64 = 0x4_FFFF_FFEF;
const NO_PRIVILEGE: u64 = 0xFFFF_FFFD;
const ABSENT: u64 = 0xFFFF_FFF0;

const WIRELESS: PortFlags = PortFlags {
    wireless: 1,
    ..CONSOLE_PORT_FLAGS
};

/// - Hypercall 195: [OFW-4.93 lv1 a:0x307BF0-0x307C24] and
///   [OFW-4.93 lv1 a:0x307CE8-0x307D28].
/// - Hypercall 196: [OFW-4.93 lv1 a:0x3079E4-0x307A18] and
///   [OFW-4.93 lv1 a:0x307B04-0x307B44].
#[test]
fn the_first_failed_check_gives_the_r3() {
    let cases = [
        (0, true, CONSOLE_PORT_FLAGS, Some(ABSENT)),
        (0, true, WIRELESS, None),
        (0, false, CONSOLE_PORT_FLAGS, Some(NO_PRIVILEGE)),
        (0, false, WIRELESS, Some(NO_PRIVILEGE)),
        (1, true, WIRELESS, Some(R5)),
        (1, false, CONSOLE_PORT_FLAGS, Some(R5)),
        (1 << 63, true, WIRELESS, Some(R5)),
    ];
    for (r5, privileged, flags, expected) in cases {
        assert_eq!(
            wlan_guard_r3(r5, privileged, flags),
            expected,
            "r5 {r5:#x}, privileged {privileged}, {flags:?}"
        );
    }
}

/// [OFW-4.93 lv1 a:0x3AB628-0x3AB638]
#[test]
fn the_wireless_flag_is_bit_45_of_the_served_hw_config() {
    let config = NODES
        .iter()
        .find(|node| node.key.path() == "sys.hw.config")
        .expect("the sys.hw.config node");
    let bit = (config.v1 >> (63 - 45)) & 1;
    assert_eq!(bit, u64::from(CONSOLE_PORT_FLAGS.wireless));
}
