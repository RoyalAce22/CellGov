use super::*;

#[test]
fn only_a_service_id_whose_handler_is_8_gets_no_reply_and_only_at_4_93() {
    // The handler returns with no call of the send function
    // [OFW-4.93 lv1 a:0x44C448-0x44C460].
    let cases = [
        ("4.92", 0x0008, false),
        ("4.93", 0x0006, false),
        ("4.93", 0x0008, true),
        ("4.93", 0x0009, false),
        ("4.93", 0x003E, false),
        ("4.93", 0x0108, true),
        ("4.93", 0x0800, false),
    ];
    for (firmware, service, silent) in cases {
        assert_eq!(
            system_manager_sends_no_reply(firmware, service),
            silent,
            "{firmware} {service:#06x}"
        );
    }
}
