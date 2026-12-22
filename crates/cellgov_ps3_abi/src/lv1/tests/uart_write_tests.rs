use super::*;
use crate::lv1::status::{zero_extended, LV1_NO_ENTRY, LV1_TYPE_MISMATCH, LV1_WRONG_STATE};

/// The first kernel request on port 10 has count 0, service 0x19000 and two sizes of 0x38.
/// [OFW-4.93 lv2_kernel a:0x8000000000229938-0x8000000000229950]
///
/// Facts: `lv1.uart.kernel_s_first_dispatcher_request.2`, `lv1.uart.kernel_s_first_dispatcher_request.4`, `lv1.uart.kernel_s_first_dispatcher_request.5`.
const KERNEL_HEADER: [u8; 16] = [
    0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0x90, 0x00, 0x00, 0x00, 0x00, 0x38, 0x00, 0x00, 0x00, 0x38,
];

/// [OFW-4.93 lv1 a:0x2F2EC8-0x2F2ED4] [OFW-4.93 lv1 a:0x2F2EF0-0x2F2EFC]
/// [OFW-4.93 lv1 a:0x2F2F10-0x2F2F1C] [OFW-4.93 lv1 a:0x2F2EDC-0x2F2EE8] lv1 builds each refusal as `(mark << 32) | status`.
#[test]
fn the_port_refusals_mark_r3_and_the_region_refusals_mark_r4() {
    assert_eq!(
        WRITE_VIRTUAL_UART_NO_PORT_R3,
        (1 << 32) | zero_extended(LV1_NO_ENTRY)
    );
    assert_eq!(
        WRITE_VIRTUAL_UART_NO_REGION_R3,
        (2 << 32) | zero_extended(LV1_NO_ENTRY)
    );
    assert_eq!(
        WRITE_VIRTUAL_UART_REGION_R3,
        (2 << 32) | zero_extended(LV1_TYPE_MISMATCH)
    );
    assert_eq!(
        WRITE_VIRTUAL_UART_NO_PEER_R3,
        (1 << 32) | zero_extended(LV1_WRONG_STATE)
    );
}

/// [OFW-4.93 lv1 a:0x2F2B98-0x2F2B9C] The handler builds the bound with `clrldi r0, -1, 2`.
#[test]
fn the_write_buffer_address_bound_is_2_to_the_62_less_1() {
    assert_eq!(VIRTUAL_UART_WRITE_ADDRESS_MAX, (1u64 << 62) - 1);
}

/// [OFW-4.93 lv1 a:0x5BD8BC] `li r5, 16` sets the header read length.
#[test]
fn the_dispatcher_header_is_16_bytes() {
    assert_eq!(DISPATCHER_HEADER_BYTES, 16);
}

/// [OFW-4.93 lv1 a:0x5BD8B8] The port function reads the header to r1 + 168.
/// [OFW-4.93 lv1 a:0x5BD910] [OFW-4.93 lv1 a:0x5BD934] It loads the service id at r1 + 172 and the request size at r1 + 176.
#[test]
fn the_header_gives_the_service_id_at_4_and_the_request_bytes_at_8() {
    assert_eq!(dispatcher_header_service(&KERNEL_HEADER), 0x19000);
    assert_eq!(dispatcher_header_request_bytes(&KERNEL_HEADER), 0x38);
    let mut header = [0u8; 16];
    header[4..8].copy_from_slice(&0x0102_0304u32.to_be_bytes());
    header[8..12].copy_from_slice(&0x0506_0708u32.to_be_bytes());
    assert_eq!(dispatcher_header_service(&header), 0x0102_0304);
    assert_eq!(dispatcher_header_request_bytes(&header), 0x0506_0708);
}

/// [OFW-4.93 lv2_kernel a:0x8000000000229938-0x8000000000229950] The constructor builds both ids with `lis` and `ori`.
#[test]
fn the_kernel_s_first_request_is_request_0x19002_of_service_0x19000() {
    assert_eq!(GAME_OS_FIRST_DISPATCHER_SERVICE, 0x19000);
    assert_eq!(GAME_OS_FIRST_DISPATCHER_REQUEST, 0x19002);
    assert_eq!(
        dispatcher_header_service(&KERNEL_HEADER),
        GAME_OS_FIRST_DISPATCHER_SERVICE
    );
}
