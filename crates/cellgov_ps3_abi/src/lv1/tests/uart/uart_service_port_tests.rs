use super::*;

#[test]
fn each_4_93_service_port_has_the_service_and_the_buffer_of_its_manager() {
    for (port, service, buffer_bytes) in [
        // The AV manager's constructor stores 0 as its port
        // [OFW-4.93 lv1 a:0x4393B8-0x4393D4], and the buffer is `li r5, 2048`
        // [OFW-4.93 lv1 a:0x438F8C-0x438F98].
        (0, VirtualUartService::AvManager, 2048),
        // The 4.93 system manager constructs port 2 with `li r4, 2` and a
        // buffer of `li r5, 2048` [OFW-4.93 lv1 a:0x44CF04-0x44CF0C].
        (2, VirtualUartService::SystemManager, 2048),
        // The secure loader code gives the dispatcher manager the port with
        // `li r5, 10` [OFW-4.93 lv1 a:0x5B7E7C], and the dispatcher manager
        // gives the buffer `li r5, 4096` [OFW-4.93 lv1 a:0x5BF1F8].
        (10, VirtualUartService::DispatcherManager, 4096),
    ] {
        assert_eq!(
            game_os_service_port("4.93", port),
            Some(&GameOsServicePort {
                firmware: "4.93",
                port,
                service,
                buffer_bytes,
            }),
            "port {port}"
        );
    }
}

#[test]
fn each_captured_port_is_a_service_port_whose_buffer_is_both_captured_sizes() {
    let from_services: Vec<GameOsVirtualUartPort> = GAME_OS_SERVICE_PORTS
        .iter()
        .map(|row| GameOsVirtualUartPort {
            firmware: row.firmware,
            port: row.port,
            rx_buffer_size: row.buffer_bytes,
            tx_buffer_size: row.buffer_bytes,
        })
        .collect();
    assert_eq!(from_services, GAME_OS_VIRTUAL_UART_PORTS);
}

#[test]
fn no_service_port_row_exists_for_another_port_or_a_firmware_whose_lv1_is_not_read() {
    for (firmware, port) in [("4.93", 1), ("4.92", 0), ("4.92", 2), ("3.70", 10), ("", 2)] {
        assert_eq!(
            game_os_service_port(firmware, port),
            None,
            "{firmware:?} {port}"
        );
    }
}
