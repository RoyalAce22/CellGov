//! Parameter 6: the count of bytes that the service did not read.

use super::*;

/// The `sc` of the 4.93 kernel's call before a send
/// [OFW-4.93 lv2_kernel a:0x8000000000016220-0x800000000001622C].
const KERNEL_SEND_SC: u64 = 0x8000_0000_0001_622C;

const PART_REFUSAL: &str = "the bytes that wait in the transmit buffer of a virtual UART port \
                            after a part of a request";

#[test]
fn the_peer_of_a_service_port_holds_0_bytes_unless_the_partition_sent_a_part_of_a_request() {
    // The bytes that the partition received are in the port's own buffer,
    // and lv1 reads the peer's count [OFW-4.93 lv1 a:0x2F3854-0x2F386C].
    let what = HypercallRefusal::UnmodelledInput {
        number: GET_VIRTUAL_UART_PARAM,
        unit: UnitId::new(1),
        pc: KERNEL_SEND_SC,
        what: unmodelled(PART_REFUSAL),
    };
    for port in [AV_PORT, SYSTEM_MANAGER_PORT, DISPATCHER_PORT] {
        let cases = [
            (state([]), value(0)),
            (state([received(port, 0x48)]), value(0)),
            (
                state([unread(port, 1)]),
                HypercallDisposition::Refused(what),
            ),
            (state([unread(port, 1), unread(port, 0)]), value(0)),
        ];
        for (index, (uart, expected)) in cases.into_iter().enumerate() {
            let mut call = status_call(port, KERNEL_SEND_SC);
            call.inputs[1] = 6;
            assert_eq!(
                get_param(&call, Some("4.93"), &uart),
                expected,
                "port {port} case {index}"
            );
        }
    }
}
