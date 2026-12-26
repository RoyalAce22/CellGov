use crate::lv1::call::*;
use crate::lv1::table::{table_entry, TableEntry};
use crate::lv1::{
    address_space, dabr, device_bus, end_of_interrupt, event_port, gpu, interrupt, interrupt_mask,
    io_irq_outlet, irq_plug, network, page_table, pause, ppe, rtc, send_event, spe, storage,
    storage_command, storage_read, storage_region, storage_region_acl, storage_region_acl_set,
    storage_region_delete, storage_status, uart,
};

/// The firmware whose lv1 the handler rows read.
const READ_FIRMWARE: &str = "4.93";

/// Firmware versions whose lv1 no handler row reads, and the empty
/// version.
const UNREAD_FIRMWARE: [&str; 7] = ["1.00", "3.55", "3.70", "4.91", "4.92", "4.94", ""];

/// One call's handler, as its group's handler table gives it.
struct HandlerRow {
    call: &'static str,
    number: u64,
    handlers: usize,
    /// The handler address that the table gives for [`READ_FIRMWARE`].
    read: Option<u32>,
    /// Whether the table has a row for each of [`UNREAD_FIRMWARE`].
    unread: [bool; UNREAD_FIRMWARE.len()],
    address: u32,
}

/// The row of `$call`, whose handler is the field `$field` of the
/// entries of `$handlers`, found by `$lookup`.
macro_rules! row {
    ($call:ident, $handlers:path, $lookup:path, $field:ident, $address:literal) => {
        HandlerRow {
            call: stringify!($call),
            number: $call,
            handlers: $handlers.len(),
            read: $lookup(READ_FIRMWARE).map(|entry| entry.$field),
            unread: UNREAD_FIRMWARE.map(|firmware| $lookup(firmware).is_some()),
            address: $address,
        }
    };
}

/// The handler rows of the hypercall groups, ascending by number.
#[rustfmt::skip]
fn handler_rows() -> Vec<HandlerRow> {
    vec![
        row!(WRITE_HTAB_ENTRY, page_table::PAGE_TABLE_HANDLERS, page_table::page_table_handlers, write, 0x2ED1C0),
        row!(CONSTRUCT_VIRTUAL_ADDRESS_SPACE, address_space::ADDRESS_SPACE_HANDLERS, address_space::address_space_handlers, construct, 0x2EC554),
        row!(INVALIDATE_HTAB_ENTRIES, page_table::PAGE_TABLE_HANDLERS, page_table::page_table_handlers, invalidate, 0x2ECDE8),
        row!(SELECT_VIRTUAL_ADDRESS_SPACE, address_space::ADDRESS_SPACE_HANDLERS, address_space::address_space_handlers, select, 0x2EAFE4),
        row!(PAUSE, pause::PAUSE_HANDLERS, pause::pause_handler, handler, 0x2EB618),
        row!(CONFIGURE_IRQ_STATE_BITMAP, interrupt::IRQ_STATE_BITMAP_HANDLERS, interrupt::irq_state_bitmap_handler, handler, 0x2EA35C),
        row!(CONNECT_IRQ_PLUG_EXT, irq_plug::IRQ_PLUG_HANDLERS, irq_plug::irq_plug_handler, handler, 0x2E9DA8),
        row!(DISCONNECT_IRQ_PLUG_EXT, irq_plug::IRQ_PLUG_HANDLERS, irq_plug::irq_plug_handler, disconnect, 0x2E9A74),
        row!(CONSTRUCT_EVENT_RECEIVE_PORT, event_port::EVENT_RECEIVE_PORT_HANDLERS, event_port::event_receive_port_handler, handler, 0x2EF424),
        row!(DESTRUCT_EVENT_RECEIVE_PORT, event_port::EVENT_RECEIVE_PORT_HANDLERS, event_port::event_receive_port_handler, destruct, 0x2EF31C),
        row!(SEND_EVENT_LOCALLY, send_event::SEND_EVENT_HANDLERS, send_event::send_event_handler, handler, 0x2EF530),
        row!(END_OF_INTERRUPT_EXT, end_of_interrupt::END_OF_INTERRUPT_HANDLERS, end_of_interrupt::end_of_interrupt_handler, handler, 0x2E9710),
        row!(DID_UPDATE_INTERRUPT_MASK, interrupt_mask::INTERRUPT_MASK_HANDLERS, interrupt_mask::interrupt_mask_handler, handler, 0x2E9354),
        row!(DESTRUCT_LOGICAL_SPE, spe::DESTRUCT_LOGICAL_SPE_HANDLERS, spe::destruct_logical_spe_handler, handler, 0x2FD878),
        row!(CONSTRUCT_LOGICAL_SPE, spe::CONSTRUCT_LOGICAL_SPE_HANDLERS, spe::construct_logical_spe_handler, handler, 0x31AB6C),
        row!(SET_SPE_INTERRUPT_MASK, spe::SPE_INTERRUPT_MASK_HANDLERS, spe::spe_interrupt_mask_handler, handler, 0x2FE570),
        row!(SET_SLB_FOR_LOGICAL_SPU, spe::slb::SPE_SLB_HANDLERS, spe::slb::spe_slb_handler, handler, 0x31AFC0),
        row!(SET_SPE_TRANSITION_NOTIFIER, spe::SPE_TRANSITION_NOTIFIER_HANDLERS, spe::spe_transition_notifier_handler, handler, 0x2FCF68),
        row!(CLEAR_SPE_INTERRUPT_STATUS, spe::CLEAR_SPE_INTERRUPT_STATUS_HANDLERS, spe::clear_spe_interrupt_status_handler, handler, 0x2FE208),
        row!(GET_SPE_INTERRUPT_STATUS, spe::interrupt_status::SPE_INTERRUPT_STATUS_HANDLERS, spe::interrupt_status::spe_interrupt_status_handler, handler, 0x2FEBA4),
        row!(GET_LOGICAL_PPE_ID, ppe::LOGICAL_PPE_ID_HANDLERS, ppe::logical_ppe_id_handler, handler, 0x2E8F38),
        row!(GET_SPE_IRQ_OUTLET, spe::SPE_IRQ_OUTLET_HANDLERS, spe::spe_irq_outlet_handler, handler, 0x2FC968),
        row!(INVALIDATE_SPE_TLB, spe::tlb::SPE_TLB_HANDLERS, spe::tlb::spe_tlb_handler, handler, 0x2FD980),
        row!(READ_HTAB_ENTRIES, page_table::PAGE_TABLE_HANDLERS, page_table::page_table_handlers, read, 0x2ECAF8),
        row!(SET_DABR, dabr::SET_DABR_HANDLERS, dabr::set_dabr_handler, handler, 0x2EB4C8),
        row!(AUTHENTICATE_PROGRAM_SEGMENT, spe::authenticate::AUTHENTICATE_PROGRAM_SEGMENT_HANDLERS, spe::authenticate::authenticate_program_segment_handler, handler, 0x31C468),
        row!(CONSTRUCT_IO_IRQ_OUTLET, io_irq_outlet::IO_IRQ_OUTLET_HANDLERS, io_irq_outlet::io_irq_outlet_handler, handler, 0x2C0604),
        row!(DESTRUCT_IO_IRQ_OUTLET, io_irq_outlet::IO_IRQ_OUTLET_HANDLERS, io_irq_outlet::io_irq_outlet_handler, destruct, 0x2BFC70),
        row!(DISABLE_SPE_EXECUTION_LOCKED, spe::disable_execution::DISABLE_SPE_EXECUTION_HANDLERS, spe::disable_execution::disable_spe_execution_handler, handler, 0x31C0C0),
        row!(LOGICAL_SPU_SET_RUN_TIMEOUT, spe::SPE_RUN_TIMEOUT_HANDLERS, spe::spe_run_timeout_handler, handler, 0x31BD54),
        row!(READ_VIRTUAL_UART, uart::VIRTUAL_UART_READ_HANDLERS, uart::virtual_uart_read_handler, handler, 0x2F429C),
        row!(WRITE_VIRTUAL_UART, uart::VIRTUAL_UART_WRITE_HANDLERS, uart::virtual_uart_write_handler, handler, 0x2F2AF4),
        row!(SET_VIRTUAL_UART_PARAM, uart::VIRTUAL_UART_SET_PARAM_HANDLERS, uart::virtual_uart_set_param_handler, handler, 0x2F4100),
        row!(GET_VIRTUAL_UART_PARAM, uart::VIRTUAL_UART_PARAM_HANDLERS, uart::virtual_uart_param_handler, handler, 0x2F3A68),
        row!(CONFIGURE_VIRTUAL_UART_IRQ, uart::VIRTUAL_UART_IRQ_HANDLERS, uart::virtual_uart_irq_handler, handler, 0x2F2810),
        row!(LOGICAL_SPU_GET_MFC_CONTROL, spe::mfc_control::SPU_GET_MFC_CONTROL_HANDLERS, spe::mfc_control::spu_get_mfc_control_handler, handler, 0x31C80C),
        row!(OPEN_DEVICE, device_bus::OPEN_DEVICE_HANDLERS, device_bus::open_device_handler, handler, 0x305A38),
        row!(CLOSE_DEVICE, device_bus::CLOSE_DEVICE_HANDLERS, device_bus::close_device_handler, handler, 0x306EEC),
        row!(MAP_DEVICE_MMIO_REGION, device_bus::MMIO_MAP_HANDLERS, device_bus::mmio_map_handler, handler, 0x306D64),
        row!(UNMAP_DEVICE_MMIO_REGION, device_bus::MMIO_UNMAP_HANDLERS, device_bus::mmio_unmap_handler, handler, 0x306C10),
        row!(ALLOCATE_DEVICE_DMA_REGION, device_bus::DMA_REGION_HANDLERS, device_bus::dma_region_handler, handler, 0x306A6C),
        row!(FREE_DEVICE_DMA_REGION, device_bus::DMA_FREE_HANDLERS, device_bus::dma_free_handler, handler, 0x306918),
        row!(MAP_DEVICE_DMA_REGION, device_bus::DMA_MAP_HANDLERS, device_bus::dma_map_handler, handler, 0x306770),
        row!(UNMAP_DEVICE_DMA_REGION, device_bus::DMA_UNMAP_HANDLERS, device_bus::dma_unmap_handler, handler, 0x30660C),
        row!(NET_ADD_MULTICAST_ADDRESS, network::NETWORK_MULTICAST_HANDLERS, network::network_multicast_handlers, add, 0x307238),
        row!(NET_REMOVE_MULTICAST_ADDRESS, network::NETWORK_MULTICAST_HANDLERS, network::network_multicast_handlers, remove, 0x3076DC),
        row!(NET_START_TX_DMA, network::NETWORK_DMA_HANDLERS, network::network_dma_handlers, start_tx, 0x307498),
        row!(NET_STOP_TX_DMA, network::NETWORK_DMA_HANDLERS, network::network_dma_handlers, stop_tx, 0x307030),
        row!(NET_START_RX_DMA, network::NETWORK_DMA_HANDLERS, network::network_dma_handlers, start_rx, 0x3087CC),
        row!(NET_STOP_RX_DMA, network::NETWORK_DMA_HANDLERS, network::network_dma_handlers, stop_rx, 0x3085C8),
        row!(NET_SET_INTERRUPT_STATUS_INDICATOR, network::STATUS_INDICATOR_HANDLERS, network::status_indicator_handler, handler, 0x308204),
        row!(NET_SET_INTERRUPT_MASK, network::INTERRUPT_MASK_HANDLERS, network::interrupt_mask_handler, handler, 0x307FE0),
        row!(NET_CONTROL, network::NET_CONTROL_HANDLERS, network::net_control_handler, handler, 0x307D2C),
        row!(NET_DRIVER_WLAN_EURUS_SEND_COMMAND, network::WLAN_HANDLERS, network::wlan_handlers, send_command, 0x307B48),
        row!(NET_DRIVER_WLAN_EURUS_PROXY, network::WLAN_HANDLERS, network::wlan_handlers, proxy, 0x30793C),
        row!(CONNECT_INTERRUPT_EVENT_RECEIVE_PORT, network::INTERRUPT_PORT_HANDLERS, network::interrupt_port_handler, handler, 0x305CF0),
        row!(DISCONNECT_INTERRUPT_EVENT_RECEIVE_PORT, network::DISCONNECT_PORT_HANDLERS, network::disconnect_port_handler, handler, 0x305B8C),
        row!(ENABLE_LOGICAL_SPE, spe::ENABLE_LOGICAL_SPE_HANDLERS, spe::enable_logical_spe_handler, handler, 0x2FD394),
        row!(GPU_OPEN, gpu::GPU_OPEN_HANDLERS, gpu::gpu_open_handler, handler, 0x20E908),
        row!(GPU_DEVICE_MAP, gpu::GPU_DEVICE_MAP_HANDLERS, gpu::gpu_device_map_handler, handler, 0x20DB58),
        row!(GPU_DEVICE_UNMAP, gpu::GPU_DEVICE_UNMAP_HANDLERS, gpu::gpu_device_unmap_handler, handler, 0x20D774),
        row!(GPU_MEMORY_ALLOCATE, gpu::GPU_MEMORY_ALLOCATE_HANDLERS, gpu::gpu_memory_allocate_handler, handler, 0x20EC9C),
        row!(GPU_MEMORY_FREE, gpu::GPU_MEMORY_FREE_HANDLERS, gpu::gpu_memory_free_handler, handler, 0x20F174),
        row!(GPU_CONTEXT_ALLOCATE, gpu::GPU_CONTEXT_ALLOCATE_HANDLERS, gpu::gpu_context_allocate_handler, handler, 0x20F5BC),
        row!(GPU_CONTEXT_FREE, gpu::GPU_CONTEXT_FREE_HANDLERS, gpu::gpu_context_free_handler, handler, 0x20FD78),
        row!(GPU_CONTEXT_IOMAP, gpu::GPU_CONTEXT_IOMAP_HANDLERS, gpu::gpu_context_iomap_handler, handler, 0x20D060),
        row!(GPU_CONTEXT_ATTRIBUTE, gpu::GPU_CONTEXT_ATTRIBUTE_HANDLERS, gpu::gpu_context_attribute_handler, handler, 0x210ACC),
        row!(GPU_CONTEXT_INTR, gpu::GPU_CONTEXT_INTR_HANDLERS, gpu::gpu_context_intr_handler, handler, 0x20CB08),
        row!(GPU_ATTRIBUTE, gpu::GPU_ATTRIBUTE_HANDLERS, gpu::gpu_attribute_handler, handler, 0x21027C),
        row!(GPU_GET_INFO, gpu::GPU_GET_INFO_HANDLERS, gpu::gpu_get_info_handler, handler, 0x20E394),
        row!(GET_RTC, rtc::GET_RTC_HANDLERS, rtc::get_rtc_handler, handler, 0x2F75B8),
        row!(STORAGE_READ, storage_read::STORAGE_READ_HANDLERS, storage_read::storage_read_handler, handler, 0x308B88),
        row!(STORAGE_WRITE, storage::STORAGE_WRITE_HANDLERS, storage::storage_write_handler, handler, 0x308A08),
        row!(STORAGE_SEND_DEVICE_COMMAND, storage_command::STORAGE_COMMAND_HANDLERS, storage_command::storage_command_handler, handler, 0x3094E4),
        row!(STORAGE_GET_ASYNC_STATUS, storage_status::STORAGE_STATUS_HANDLERS, storage_status::storage_status_handler, handler, 0x3093AC),
        row!(STORAGE_CREATE_REGION, storage_region::CREATE_REGION_HANDLERS, storage_region::create_region_handler, handler, 0x3090F4),
        row!(STORAGE_DELETE_REGION, storage_region_delete::DELETE_REGION_HANDLERS, storage_region_delete::delete_region_handler, handler, 0x308FB4),
        row!(STORAGE_SET_REGION_ACL, storage_region_acl_set::SET_REGION_ACL_HANDLERS, storage_region_acl_set::set_region_acl_handler, handler, 0x308D08),
        row!(STORAGE_GET_REGION_ACL, storage_region_acl::REGION_ACL_HANDLERS, storage_region_acl::region_acl_handler, handler, 0x308E5C),
    ]
}

/// Keep the minimum at 47 as new handler rows are added.
const HANDLER_ROWS_AT_LEAST: usize = 47;

#[test]
fn every_handler_row_is_the_live_table_entry() {
    let rows = handler_rows();
    assert!(
        rows.len() >= HANDLER_ROWS_AT_LEAST,
        "{} rows, fewer than {HANDLER_ROWS_AT_LEAST}",
        rows.len()
    );
    let mut previous = None;
    for row in &rows {
        let at = format!("{} ({})", row.call, row.number);
        assert!(previous < Some(row.number), "{at}: rows ascend by number");
        previous = Some(row.number);
        assert_eq!(row.handlers, 1, "{at}: handler table length");
        assert_eq!(
            row.read,
            Some(row.address),
            "{at}: the {READ_FIRMWARE} handler"
        );
        assert_eq!(
            table_entry(READ_FIRMWARE, row.number),
            Some(TableEntry::Handler(row.address)),
            "{at}: the {READ_FIRMWARE} table entry"
        );
        for (firmware, found) in UNREAD_FIRMWARE.iter().zip(row.unread) {
            assert!(!found, "{at}: a handler row for firmware {firmware:?}");
        }
    }
}
