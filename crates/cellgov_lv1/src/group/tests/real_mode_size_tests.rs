use cellgov_ps3_abi::lv1::interrupt::IRQ_STATE_BITMAP_HANDLERS;
use cellgov_ps3_abi::lv1::network::STATUS_INDICATOR_HANDLERS;
use cellgov_ps3_abi::lv1::page_table::PAGE_TABLE_HANDLERS;
use cellgov_ps3_abi::lv1::uart::{
    VIRTUAL_UART_IRQ_HANDLERS, VIRTUAL_UART_READ_HANDLERS, VIRTUAL_UART_WRITE_HANDLERS,
};

use crate::group::memory::region::real_mode_size;

/// The handlers that refuse a firmware whose real mode size no source
/// gives, each with the firmware of its handler rows.
fn handler_firmwares() -> [(&'static str, Vec<&'static str>); 6] {
    [
        (
            "interrupt state bitmap",
            IRQ_STATE_BITMAP_HANDLERS
                .iter()
                .map(|row| row.firmware)
                .collect(),
        ),
        (
            "page table",
            PAGE_TABLE_HANDLERS.iter().map(|row| row.firmware).collect(),
        ),
        (
            "status indicator",
            STATUS_INDICATOR_HANDLERS
                .iter()
                .map(|row| row.firmware)
                .collect(),
        ),
        (
            "virtual UART interrupt",
            VIRTUAL_UART_IRQ_HANDLERS
                .iter()
                .map(|row| row.firmware)
                .collect(),
        ),
        (
            "virtual UART read",
            VIRTUAL_UART_READ_HANDLERS
                .iter()
                .map(|row| row.firmware)
                .collect(),
        ),
        (
            "virtual UART write",
            VIRTUAL_UART_WRITE_HANDLERS
                .iter()
                .map(|row| row.firmware)
                .collect(),
        ),
    ]
}

#[test]
fn every_handler_row_firmware_has_a_real_mode_size() {
    // While this holds, no handler in the table reaches its refusal of a
    // firmware whose real mode size no source gives.
    for (handler, firmwares) in handler_firmwares() {
        assert!(!firmwares.is_empty(), "{handler}: no handler row");
        let unsourced: Vec<&str> = firmwares
            .iter()
            .copied()
            .filter(|fw| real_mode_size(fw).is_none())
            .collect();
        assert_eq!(
            unsourced,
            Vec::<&str>::new(),
            "{handler}: handler row firmware with no real mode size, of {firmwares:?}"
        );
    }
}
