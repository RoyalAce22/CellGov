use super::*;
use cellgov_ps3_abi::lv1::uart::game_os_dispatcher_reply;

#[test]
fn the_dispatcher_data_hold_both_codes_as_big_endian_halfwords_at_2_and_4() {
    let identity = ConsoleIdentity {
        product_code: 0x1234,
        product_sub_code: 0x5678,
        ..SYNTHETIC_CONSOLE_IDENTITY
    };
    assert_eq!(
        identity.dispatcher_data(),
        [0, 0, 0x12, 0x34, 0x56, 0x78, 0, 0]
    );
}

#[test]
fn the_device_id_holds_the_company_both_codes_and_the_synthetic_unique_bytes() {
    let identity = ConsoleIdentity {
        product_code: 0x1234,
        product_sub_code: 0x5678,
        ..SYNTHETIC_CONSOLE_IDENTITY
    };
    // Two zero bytes, the company 1, the product code and the product sub
    // code come first [PS3DEVWIKI-IDPS s:Structure].
    assert_eq!(identity.device_id(), *b"\0\0\0\x01\x12\x34\x56\x78CellGov!");
}

#[test]
fn the_synthetic_product_code_is_the_device_type_that_cellgov_serves_for_request_0x19002() {
    // The kernel compares the product code and data bytes 8 to 15 of the
    // device type with the same codes
    // [OFW-4.93 lv2_kernel a:0x800000000022a10c-0x800000000022a118]
    // [OFW-4.93 lv2_kernel a:0x800000000022a024-0x800000000022a07c].
    let device_type = game_os_dispatcher_reply("4.93", 0x19000, 0x19002)
        .expect("a source gives the reply to request 0x19002")
        .data;
    let low: [u8; 8] = device_type[8..].try_into().unwrap();
    assert_eq!(
        u64::from_be_bytes(low),
        u64::from(SYNTHETIC_CONSOLE_IDENTITY.product_code)
    );
}

#[test]
fn no_synthetic_value_that_the_kernel_refuses_as_all_0_is_all_0() {
    for (field, bytes) in [
        // The kernel function that tests the device ID returns an error
        // when its bytes are all 0
        // [OFW-4.93 lv2_kernel a:0x8000000000051608-0x80000000000516d8].
        ("device_id", &SYNTHETIC_CONSOLE_IDENTITY.device_id()[..]),
        // The kernel's function fails for an r4 of 0
        // [OFW-4.93 lv2_kernel a:0x80000000000a36c4-0x80000000000a36c8].
        (
            "mac_address",
            &SYNTHETIC_CONSOLE_IDENTITY.mac_address.to_be_bytes()[..],
        ),
    ] {
        assert!(bytes.iter().any(|&byte| byte != 0), "{field}: all 0");
    }
}

#[test]
fn the_synthetic_product_sub_code_is_in_the_range_1_to_12() {
    // The kernel tests the range 1 to 12
    // [OFW-4.93 lv2_kernel a:0x8000000000058a7c-0x8000000000058a88].
    assert!((1..=12).contains(&SYNTHETIC_CONSOLE_IDENTITY.product_sub_code));
}
