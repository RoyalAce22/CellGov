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
| [dispatch.md](dispatch.md) | The hypercall vector: the `sc` vector and its table, the `rfid` and `hrfid` returns, the external interrupt raise and handler, the interprocessor and device interrupts, and the decrementer wake. |
| [interrupt.md](interrupt.md) | The interrupts: `construct_io_irq_outlet`, `destruct_io_irq_outlet`, and the event, raise and clear functions of the interrupt state. |
| [memory.md](memory.md) | The memory group: `write_htab_entry`, the region function, and the region teardown of a logical SPE. |
| [network.md](network.md) | The network device: `net_set_interrupt_status_indicator`, `net_control`, `net_set_interrupt_mask`, and the interrupt event port calls. |
| [partition.md](partition.md) | The partition calls: `get_logical_partition_id`, the logical console calls, and `shutdown_logical_partition`. |
| [spe.md](spe.md) | The logical SPEs: `destruct_logical_spe`, `clear_spe_interrupt_status`, `get_spe_irq_outlet`, `construct_logical_spe`, `set_spe_transition_notifier`, and the type 1 teardown's regions. |
| [storage.md](storage.md) | The storage devices: `storage_read`, `storage_write`, `storage_send_device_command`, `storage_get_async_status`, the region calls, and the storage device registration. |
| [uart.md](uart.md) | The virtual UART: `read_virtual_uart`, `write_virtual_uart`, `set_virtual_uart_param`, `get_virtual_uart_param`, `configure_virtual_uart_irq`, and the dispatcher manager and system manager services. |
