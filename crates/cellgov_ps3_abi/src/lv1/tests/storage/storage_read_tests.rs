use super::*;

/// [OFW-4.93 lv1 a:0x2515C0] `li r0, -6`; [OFW-4.93 lv1 a:0x251580]
/// `li r0, -11`; [OFW-4.93 lv1 a:0x2593DC] `li r3, -17`;
/// [OFW-4.93 lv1 a:0x259394] `li r3, -6`.
#[test]
fn the_read_core_and_method_statuses_keep_their_lv1_values() {
    assert_eq!(STORAGE_READ_NO_DEVICE_STATUS, -6);
    assert_eq!(STORAGE_READ_NOT_READY_STATUS, -11);
    assert_eq!(NOTIFY_READ_BAD_REQUEST_STATUS, -17);
    assert_eq!(NOTIFY_READ_NO_RECORD_STATUS, -6);
}

/// [OFW-4.93 lv1 a:0x25946C] `clrlwi r0, r11, 31`;
/// [OFW-4.93 lv1 a:0x259524] `rlwinm r0, r11, 0, 30, 30`;
/// [OFW-4.93 lv1 a:0x2595EC] `rlwinm r0, r11, 0, 29, 29`.
#[test]
fn the_three_event_mask_bits_are_bits_0_1_and_2() {
    assert_eq!(
        [
            NOTIFY_READ_TYPE0_EVENT_BIT,
            NOTIFY_READ_DEVICE_EVENT_BIT,
            NOTIFY_READ_QUEUED_EVENT_BIT,
        ],
        [1, 2, 4]
    );
}
