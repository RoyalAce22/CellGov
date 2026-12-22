# lv1 fact pages

The facts of the lv1 hypercalls, read from the decrypted `lv1.self` and
the LV2 kernel of each firmware with `cellgov dev disasm`, and from
captures of the reference console. The repository holds no byte of
either image, only these facts. One page covers one hypercall group of
`cellgov_lv1`, and the ABI facts in `cellgov_ps3_abi` of the same
hypercalls. [../README.md](../README.md) gives the form of a page.

| Page | Hypercall group |
| --- | --- |
| [device_bus.md](device_bus.md) | The device bus: `open_device`, `close_device`, the DMA region and mapping calls, the MMIO mapping calls, `allocate_io_segment`, `release_io_segment`, `put_iopte`, and the storage bus open. |
| [dispatch.md](dispatch.md) | The hypercall vector: the `sc` vector and its table, the `rfid` and `hrfid` returns, the external interrupt raise and handler, the interprocessor and device interrupts, the decrementer wake, the vector's statuses by firmware, and the hypercall table sites. |
| [gpu.md](gpu.md) | The GPU: `gpu_open`, the GPU object table and state word, and lv1's settings table. |
| [interrupt.md](interrupt.md) | The interrupts: `construct_io_irq_outlet`, `destruct_io_irq_outlet`, `construct_event_receive_port`, `destruct_event_receive_port`, `send_event_locally`, `end_of_interrupt_ext`, `connect_irq_plug_ext`, `disconnect_irq_plug_ext`, `pause`, `configure_irq_state_bitmap`, `did_update_interrupt_mask`, and the event, raise and clear functions of the interrupt state. |
| [memory.md](memory.md) | The memory group: `write_htab_entry`, `read_htab_entries`, `invalidate_htab_entries`, `map_htab`, `construct_virtual_address_space`, the region function, and the region teardown of a logical SPE. |
| [network.md](network.md) | The network device: `net_set_interrupt_status_indicator`, `net_control`, `net_set_interrupt_mask`, and the interrupt event port calls. |
| [partition.md](partition.md) | The partition calls: `get_logical_partition_id`, the logical console calls, `shutdown_logical_partition`, `read_repository_node`, `get_logical_ppe_id`, `set_dabr` and `get_rtc`. |
| [spe.md](spe.md) | The logical SPEs: `destruct_logical_spe`, `clear_spe_interrupt_status`, `get_spe_irq_outlet`, `construct_logical_spe`, `set_spe_transition_notifier`, `logical_spu_set_run_timeout`, `enable_logical_spe`, `set_spe_interrupt_mask`, the regions and shadow page of a type 1 SPE, and the type 1 teardown's regions. |
| [storage.md](storage.md) | The storage devices: `storage_read`, `storage_write`, `storage_send_device_command`, `storage_get_async_status`, the region calls, and the storage device registration. |
| [uart.md](uart.md) | The virtual UART: `read_virtual_uart`, `write_virtual_uart`, `set_virtual_uart_param`, `get_virtual_uart_param`, `configure_virtual_uart_irq`, and the dispatcher manager and system manager services. |
