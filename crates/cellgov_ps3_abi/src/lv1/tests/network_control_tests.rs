use super::*;
use crate::lv1::network::{
    network_dma_device_r3, NETWORK_DMA_BUS_RANGE_R3, NETWORK_DMA_NO_BUS_R3,
    NETWORK_DMA_NO_DEVICE_R3, NETWORK_DMA_START_BUSY_R3, NETWORK_DMA_START_R6_R3,
    NETWORK_DMA_WRONG_STATE_R3, NETWORK_MULTICAST_ABSENT_R3, NETWORK_MULTICAST_ADDRESS_R3,
    NETWORK_MULTICAST_FULL_R3, NETWORK_MULTICAST_HELD_R3, NETWORK_MULTICAST_R6_R3,
};
use crate::lv1::r3_marks::high_word_marked;
use crate::lv1::status::{LV1_DUPLICATE_ENTRY, LV1_ILLEGAL_PARAMETER_VALUE, LV1_NO_ENTRY};

/// - [OFW-4.93 lv1 a:0x307FB0-0x307FBC] builds -17 with mark 1.
/// - [OFW-4.93 lv1 a:0x307F0C-0x307F18] builds -6 with mark 1.
/// - [OFW-4.93 lv1 a:0x307E6C-0x307E78] builds -6 with mark 2.
/// - [OFW-4.93 lv1 a:0x307F9C-0x307FA8] builds -17 with mark 4.
/// - [OFW-4.93 lv1 a:0x3076AC-0x3076B8],
///   [OFW-4.93 lv1 a:0x307208-0x307214],
///   [OFW-4.93 lv1 a:0x3089D8-0x3089E4] and
///   [OFW-4.93 lv1 a:0x30879C-0x3087A8] build -17 with mark 1.
/// - [OFW-4.93 lv1 a:0x30767C-0x307688],
///   [OFW-4.93 lv1 a:0x3071E0-0x3071EC],
///   [OFW-4.93 lv1 a:0x3089B0-0x3089BC] and
///   [OFW-4.93 lv1 a:0x308778-0x308784] build -6 with mark 1.
/// - [OFW-4.93 lv1 a:0x3075C8-0x3075D4],
///   [OFW-4.93 lv1 a:0x307150-0x30715C],
///   [OFW-4.93 lv1 a:0x3088FC-0x308908] and
///   [OFW-4.93 lv1 a:0x3086E8-0x3086F4] build -6 with mark 2.
/// - [OFW-4.93 lv1 a:0x307668-0x307674] and
///   [OFW-4.93 lv1 a:0x30899C-0x3089A8] build -17 with mark 8.
/// - [OFW-4.93 lv1 a:0x307594-0x30759C],
///   [OFW-4.93 lv1 a:0x30711C-0x307124],
///   [OFW-4.93 lv1 a:0x3088C8-0x3088D0] and
///   [OFW-4.93 lv1 a:0x3086B4-0x3086BC] build -11 with no mark.
/// - [OFW-4.93 lv1 a:0x243588-0x24359C] and
///   [OFW-4.93 lv1 a:0x242A08] give -9.
/// - [OFW-4.93 lv1 a:0x3076A4] and
///   [OFW-4.93 lv1 a:0x3089D0] keep its low word.
/// - [OFW-4.93 lv1 a:0x307440-0x307460] marks a -17 and a -7 with 4.
/// - [OFW-4.93 lv1 a:0x30744C] keeps the low word of a -2.
/// - [OFW-4.93 lv1 a:0x3078E4-0x307904] marks a -17 and a -6 with 4.
/// - [OFW-4.93 lv1 a:0x307408-0x307414] and
///   [OFW-4.93 lv1 a:0x3078AC-0x3078B8] build -17 with mark 8.
#[test]
fn each_marked_status_is_its_lv1_status_with_the_mark_in_the_high_word() {
    let range = |mark| high_word_marked(mark, LV1_ILLEGAL_PARAMETER_VALUE);
    let entry = |mark| high_word_marked(mark, LV1_NO_ENTRY);
    let cases = [
        (
            "NET_CONTROL_BUS_RANGE_R3",
            NET_CONTROL_BUS_RANGE_R3,
            range(1),
        ),
        (
            "NET_CONTROL_NOT_IMPLEMENTED_R3",
            NET_CONTROL_NOT_IMPLEMENTED_R3,
            0xFFFF_FFEC,
        ),
        ("NET_CONTROL_NO_BUS_R3", NET_CONTROL_NO_BUS_R3, entry(1)),
        (
            "NET_CONTROL_NO_DEVICE_R3",
            NET_CONTROL_NO_DEVICE_R3,
            entry(2),
        ),
        (
            "NET_CONTROL_REQUEST_RANGE_R3",
            NET_CONTROL_REQUEST_RANGE_R3,
            range(4),
        ),
        (
            "NET_CONTROL_WRONG_STATE_R3",
            NET_CONTROL_WRONG_STATE_R3,
            0xFFFF_FFF5,
        ),
        (
            "NETWORK_DMA_BUS_RANGE_R3",
            NETWORK_DMA_BUS_RANGE_R3,
            range(1),
        ),
        ("NETWORK_DMA_NO_BUS_R3", NETWORK_DMA_NO_BUS_R3, entry(1)),
        (
            "NETWORK_DMA_NO_DEVICE_R3",
            NETWORK_DMA_NO_DEVICE_R3,
            entry(2),
        ),
        (
            "NETWORK_DMA_START_BUSY_R3",
            NETWORK_DMA_START_BUSY_R3,
            0xFFFF_FFF7,
        ),
        ("NETWORK_DMA_START_R6_R3", NETWORK_DMA_START_R6_R3, range(8)),
        (
            "NETWORK_DMA_WRONG_STATE_R3",
            NETWORK_DMA_WRONG_STATE_R3,
            0xFFFF_FFF5,
        ),
        (
            "NETWORK_MULTICAST_ABSENT_R3",
            NETWORK_MULTICAST_ABSENT_R3,
            entry(4),
        ),
        (
            "NETWORK_MULTICAST_ADDRESS_R3",
            NETWORK_MULTICAST_ADDRESS_R3,
            range(4),
        ),
        (
            "NETWORK_MULTICAST_FULL_R3",
            NETWORK_MULTICAST_FULL_R3,
            0xFFFF_FFFE,
        ),
        (
            "NETWORK_MULTICAST_HELD_R3",
            NETWORK_MULTICAST_HELD_R3,
            high_word_marked(4, LV1_DUPLICATE_ENTRY),
        ),
        ("NETWORK_MULTICAST_R6_R3", NETWORK_MULTICAST_R6_R3, range(8)),
    ];
    assert_eq!(cases.len(), 17);
    for (name, status, r3) in cases {
        assert_eq!(status, r3, "{name}");
    }
}

/// - [OFW-4.93 lv1 a:0x307DD4-0x307DE8] compares all 64 bits of r3 and r4.
/// - [OFW-4.93 lv1 a:0x307530-0x307544],
///   [OFW-4.93 lv1 a:0x3070B8-0x3070CC],
///   [OFW-4.93 lv1 a:0x308864-0x308878] and
///   [OFW-4.93 lv1 a:0x308650-0x308664] compare all 64 bits of r3 and r4.
#[test]
fn the_device_checks_run_range_then_bus_then_device() {
    type DeviceCheck = fn(u64, u64) -> Option<u64>;
    let handlers: [(&str, DeviceCheck, [u64; 3]); 2] = [
        (
            "net control",
            net_control_device_r3,
            [
                NET_CONTROL_BUS_RANGE_R3,
                NET_CONTROL_NO_BUS_R3,
                NET_CONTROL_NO_DEVICE_R3,
            ],
        ),
        (
            "network DMA",
            network_dma_device_r3,
            [
                NETWORK_DMA_BUS_RANGE_R3,
                NETWORK_DMA_NO_BUS_R3,
                NETWORK_DMA_NO_DEVICE_R3,
            ],
        ),
    ];
    for (handler, check, [bus_range, no_bus, no_device]) in handlers {
        let cases = [
            (5, 1, Some(bus_range)),
            ((1 << 32) | 1, 0, Some(bus_range)),
            (u64::MAX, 0, Some(bus_range)),
            (0, 0, Some(no_bus)),
            (4, 1, Some(no_bus)),
            (1, 1, Some(no_device)),
            (1, 1 << 32, Some(no_device)),
            (1, 0, None),
        ];
        assert_eq!(cases.len(), 8);
        for (bus, device, r3) in cases {
            assert_eq!(
                check(bus, device),
                r3,
                "{handler}: bus {bus:#x} device {device:#x}"
            );
        }
    }
}

/// [OFW-4.93 lv1 a:0x307F40-0x307F48] passes a code minus 1 up to 10.
/// [OFW-4.93 lv1 a:0x307F84-0x307F98] passes a code minus 1 up to
/// 0x8000000000000001.
#[test]
fn the_request_check_passes_1_to_its_maximum_unsigned() {
    let cases = [
        (
            0,
            Some(NET_CONTROL_REQUEST_RANGE_R3),
            Some(NET_CONTROL_REQUEST_RANGE_R3),
        ),
        (1, None, None),
        (11, None, None),
        (12, Some(NET_CONTROL_REQUEST_RANGE_R3), None),
        (
            0x8000_0000_0000_0002,
            Some(NET_CONTROL_REQUEST_RANGE_R3),
            None,
        ),
        (
            0x8000_0000_0000_0003,
            Some(NET_CONTROL_REQUEST_RANGE_R3),
            Some(NET_CONTROL_REQUEST_RANGE_R3),
        ),
        (
            u64::MAX,
            Some(NET_CONTROL_REQUEST_RANGE_R3),
            Some(NET_CONTROL_REQUEST_RANGE_R3),
        ),
    ];
    assert_eq!(cases.len(), 7);
    for (request, plain, privileged) in cases {
        assert_eq!(
            net_control_request_range_r3(request, false),
            plain,
            "request {request:#x}"
        );
        assert_eq!(
            net_control_request_range_r3(request, true),
            privileged,
            "privileged request {request:#x}"
        );
    }
}
