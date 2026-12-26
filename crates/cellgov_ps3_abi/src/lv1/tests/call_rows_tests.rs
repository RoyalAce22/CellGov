use crate::lv1::call::*;

/// One row of the hypercall table, as a group's facts expect it.
struct CallRow {
    call: &'static str,
    konst: u64,
    number: u64,
    name: &'static str,
    inputs: u8,
    outputs: u8,
    /// The copy of `lv1call.h` that gives the row.
    source: CallSource,
    alias: Option<Alias>,
}

/// The row of `$call` from the copy `$source` of `lv1call.h`. The second
/// form also gives the alias `$alias` from `$alias_source`.
macro_rules! call {
    ($call:ident, $number:literal, $name:literal, $inputs:literal, $outputs:literal, $source:ident) => {
        CallRow {
            call: stringify!($call),
            konst: $call,
            number: $number,
            name: $name,
            inputs: $inputs,
            outputs: $outputs,
            source: CallSource::$source,
            alias: None,
        }
    };
    ($call:ident, $number:literal, $name:literal, $inputs:literal, $outputs:literal, $source:ident, $alias:literal, $alias_source:ident) => {
        CallRow {
            alias: Some(Alias {
                name: $alias,
                source: AliasSource::$alias_source,
            }),
            ..call!($call, $number, $name, $inputs, $outputs, $source)
        }
    };
}

/// The rows of the hypercall groups' calls, ascending by number.
///
/// A `Linux` row is the `LV1_CALL` row of Linux `lv1call.h`. The rows of 99,
/// 138 and 167 are `undocumented_function` rows of the OtherOS++ copy. The
/// alias of 99 is psdevwiki's name. CellGov named 138 and 167 from their
/// handlers.
#[rustfmt::skip]
const CALLS: &[CallRow] = &[
    call!(ALLOCATE_MEMORY, 0, "allocate_memory", 4, 2, Linux),
    call!(PAUSE, 9, "pause", 1, 0, Linux),
    call!(CONFIGURE_IRQ_STATE_BITMAP, 11, "configure_irq_state_bitmap", 3, 0, Linux),
    call!(CONNECT_IRQ_PLUG_EXT, 12, "connect_irq_plug_ext", 5, 0, Linux),
    call!(DISCONNECT_IRQ_PLUG_EXT, 17, "disconnect_irq_plug_ext", 3, 0, Linux),
    call!(CONSTRUCT_EVENT_RECEIVE_PORT, 18, "construct_event_receive_port", 0, 1, Linux),
    call!(DESTRUCT_EVENT_RECEIVE_PORT, 19, "destruct_event_receive_port", 1, 0, Linux),
    call!(SEND_EVENT_LOCALLY, 24, "send_event_locally", 1, 0, Linux),
    call!(END_OF_INTERRUPT_EXT, 30, "end_of_interrupt_ext", 3, 0, Linux),
    call!(DID_UPDATE_INTERRUPT_MASK, 31, "did_update_interrupt_mask", 2, 0, Linux),
    call!(DESTRUCT_LOGICAL_SPE, 54, "destruct_logical_spe", 1, 0, Linux),
    call!(CONSTRUCT_LOGICAL_SPE, 57, "construct_logical_spe", 7, 6, Linux),
    call!(SET_SPE_INTERRUPT_MASK, 61, "set_spe_interrupt_mask", 3, 0, Linux),
    call!(SET_SPE_TRANSITION_NOTIFIER, 64, "set_spe_transition_notifier", 3, 0, Linux),
    call!(CLEAR_SPE_INTERRUPT_STATUS, 66, "clear_spe_interrupt_status", 4, 0, Linux),
    call!(GET_LOGICAL_PPE_ID, 69, "get_logical_ppe_id", 0, 1, Linux),
    call!(GET_SPE_IRQ_OUTLET, 78, "get_spe_irq_outlet", 2, 1, Linux),
    call!(AUTHENTICATE_PROGRAM_SEGMENT, 99, "undocumented_function_99", 2, 0, OtherOsPlusPlus, "authenticate_program_segment", Psdevwiki),
    call!(CONSTRUCT_IO_IRQ_OUTLET, 120, "construct_io_irq_outlet", 1, 1, Linux),
    call!(DESTRUCT_IO_IRQ_OUTLET, 121, "destruct_io_irq_outlet", 1, 0, Linux),
    call!(LOGICAL_SPU_SET_RUN_TIMEOUT, 138, "undocumented_function_138", 2, 0, OtherOsPlusPlus, "logical_spu_set_run_timeout", CellGov),
    call!(READ_VIRTUAL_UART, 162, "read_virtual_uart", 3, 1, Linux),
    call!(WRITE_VIRTUAL_UART, 163, "write_virtual_uart", 3, 1, Linux),
    call!(SET_VIRTUAL_UART_PARAM, 164, "set_virtual_uart_param", 3, 0, Linux),
    call!(GET_VIRTUAL_UART_PARAM, 165, "get_virtual_uart_param", 2, 1, Linux),
    call!(CONFIGURE_VIRTUAL_UART_IRQ, 166, "configure_virtual_uart_irq", 1, 1, Linux),
    call!(LOGICAL_SPU_GET_MFC_CONTROL, 167, "undocumented_function_167", 2, 1, OtherOsPlusPlus, "logical_spu_get_mfc_control", CellGov),
    call!(OPEN_DEVICE, 170, "open_device", 3, 0, Linux),
    call!(MAP_DEVICE_MMIO_REGION, 172, "map_device_mmio_region", 5, 1, Linux),
    call!(UNMAP_DEVICE_MMIO_REGION, 173, "unmap_device_mmio_region", 3, 0, Linux),
    call!(ALLOCATE_DEVICE_DMA_REGION, 174, "allocate_device_dma_region", 5, 1, Linux),
    call!(FREE_DEVICE_DMA_REGION, 175, "free_device_dma_region", 3, 0, Linux),
    call!(MAP_DEVICE_DMA_REGION, 176, "map_device_dma_region", 6, 0, Linux),
    call!(UNMAP_DEVICE_DMA_REGION, 177, "unmap_device_dma_region", 4, 0, Linux),
    call!(NET_SET_INTERRUPT_STATUS_INDICATOR, 191, "net_set_interrupt_status_indicator", 4, 0, Linux),
    call!(NET_SET_INTERRUPT_MASK, 193, "net_set_interrupt_mask", 4, 0, Linux),
    call!(NET_CONTROL, 194, "net_control", 6, 2, Linux),
    call!(CONNECT_INTERRUPT_EVENT_RECEIVE_PORT, 197, "connect_interrupt_event_receive_port", 4, 0, Linux),
    call!(DISCONNECT_INTERRUPT_EVENT_RECEIVE_PORT, 198, "disconnect_interrupt_event_receive_port", 4, 0, Linux),
    call!(ENABLE_LOGICAL_SPE, 207, "enable_logical_spe", 2, 0, Linux),
    call!(GPU_OPEN, 210, "gpu_open", 1, 0, Linux),
    call!(GPU_MEMORY_ALLOCATE, 214, "gpu_memory_allocate", 5, 2, Linux),
    call!(GPU_MEMORY_FREE, 216, "gpu_memory_free", 1, 0, Linux),
    call!(GPU_CONTEXT_ALLOCATE, 217, "gpu_context_allocate", 2, 5, Linux),
    call!(GPU_CONTEXT_FREE, 218, "gpu_context_free", 1, 0, Linux),
    call!(GPU_CONTEXT_IOMAP, 221, "gpu_context_iomap", 5, 0, Linux),
    call!(GPU_CONTEXT_ATTRIBUTE, 225, "gpu_context_attribute", 6, 0, Linux),
    call!(GPU_CONTEXT_INTR, 227, "gpu_context_intr", 1, 1, Linux),
    call!(STORAGE_READ, 245, "storage_read", 6, 1, Linux),
    call!(STORAGE_WRITE, 246, "storage_write", 6, 1, Linux),
    call!(STORAGE_SEND_DEVICE_COMMAND, 248, "storage_send_device_command", 6, 1, Linux),
    call!(STORAGE_GET_ASYNC_STATUS, 249, "storage_get_async_status", 1, 2, Linux),
];

/// The minimum row count catches missing calls and permits new rows.
const CALL_ROWS_AT_LEAST: usize = 43;

#[test]
fn every_lv1_call_row_carries_its_header_number_name_and_counts() {
    assert!(
        CALLS.len() >= CALL_ROWS_AT_LEAST,
        "{} rows, fewer than {CALL_ROWS_AT_LEAST}",
        CALLS.len()
    );
    let mut previous = None;
    for row in CALLS {
        let at = format!("{} ({})", row.call, row.number);
        assert!(previous < Some(row.number), "{at}: rows ascend by number");
        previous = Some(row.number);
        assert_eq!(row.konst, row.number, "{at}: number");
        let Some(found) = lookup(row.konst) else {
            panic!("{at}: no row in the hypercall table");
        };
        assert_eq!(found.name, row.name, "{at}: name");
        assert_eq!(found.inputs, row.inputs, "{at}: inputs");
        assert_eq!(found.outputs, row.outputs, "{at}: outputs");
        assert_eq!(found.source, row.source, "{at}: source");
        assert_eq!(found.alias, row.alias, "{at}: alias");
    }
}
