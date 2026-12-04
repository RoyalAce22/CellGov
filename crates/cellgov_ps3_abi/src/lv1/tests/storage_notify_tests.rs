use super::*;

/// [OFW-4.93 lv1 a:0x25A6B8] `li r31, -17`; [OFW-4.93 lv1 a:0x2539C8]
/// `li r10, -9`; [OFW-4.93 lv1 a:0x254500] `li r3, -3`.
#[test]
fn the_notification_write_statuses_keep_their_linux_values() {
    assert_eq!(NOTIFY_WRITE_BAD_REQUEST_STATUS, -17);
    assert_eq!(NOTIFY_REQUESTS_FULL_STATUS, -9);
    assert_eq!(NOTIFY_WRITE_BUFFER_PAST_REGION_STATUS, -3);
}

/// [OFW-4.93 lv1 a:0x25398C-0x2539A0] `li -1; clrldi 48; cmpd`: the
/// bitmap is full at 0xFFFF.
#[test]
fn the_request_bitmap_holds_one_bit_for_each_tag() {
    assert_eq!(0xFFFF_u64.count_ones(), u32::from(NOTIFY_REQUEST_TAGS));
}
