use super::*;

#[test]
fn requests_0x19003_and_0x19004_of_service_0x19000_have_identity_reply_data_at_4_93() {
    // The size function of each class gives both counts
    // [OFW-4.93 lv2_kernel a:0x8000000000229a74]
    // [OFW-4.93 lv2_kernel a:0x8000000000229f34]. lv1 has a default rule
    // for 0x19004 that permits each authority id
    // [OFW-4.93 lv1 a:0x5C5D24-0x5C5D30], and three rules for 0x19003
    // [OFW-4.93 lv1 a:0x5C5CB4-0x5C5D14].
    for (request, access, bytes, data) in [
        (
            0x19003,
            DispatcherAccess::Rules(DEVICE_ID_ACCESS_RULES),
            0x38,
            GameOsIdentityData::DeviceId,
        ),
        (
            0x19004,
            DispatcherAccess::EachId,
            0x30,
            GameOsIdentityData::ProductCodes,
        ),
    ] {
        assert_eq!(
            game_os_identity_dispatcher_request("4.93", 0x19000, request),
            Some(&GameOsIdentityDispatcherRequest {
                firmware: "4.93",
                service: 0x19000,
                request,
                access,
                bytes,
                status: 0,
                data,
            }),
            "{request:#x}"
        );
    }
}

#[test]
fn no_other_firmware_service_or_request_has_identity_reply_data() {
    assert_eq!(GAME_OS_IDENTITY_DISPATCHER_REQUESTS.len(), 2);
    for (firmware, service, request) in [
        ("4.92", 0x19000, 0x19003),
        ("4.92", 0x19000, 0x19004),
        ("4.93", 0x5000, 0x19003),
        ("4.93", 0x5000, 0x19004),
        ("4.93", 0x19000, 0x19002),
        ("4.93", 0x19000, 0x19005),
    ] {
        assert_eq!(
            game_os_identity_dispatcher_request(firmware, service, request),
            None,
            "{firmware} {service:#x} {request:#x}"
        );
    }
}

#[test]
fn the_identity_data_end_at_the_last_byte_of_the_reply() {
    assert_eq!(GAME_OS_IDENTITY_DISPATCHER_REQUESTS.len(), 2);
    for row in GAME_OS_IDENTITY_DISPATCHER_REQUESTS {
        let data_bytes = match row.data {
            GameOsIdentityData::ProductCodes => DISPATCHER_IDENTITY_DATA_BYTES,
            GameOsIdentityData::DeviceId => DISPATCHER_DEVICE_ID_BYTES,
        };
        assert_eq!(
            DISPATCHER_REPLY_DATA_OFFSET + data_bytes,
            row.bytes as usize,
            "{:#x}",
            row.request
        );
    }
}
