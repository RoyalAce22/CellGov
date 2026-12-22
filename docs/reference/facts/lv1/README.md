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
| [network.md](network.md) | The network device: `net_set_interrupt_status_indicator`, `net_control`, `net_set_interrupt_mask`, and the interrupt event port calls. |
| [spe.md](spe.md) | The logical SPEs: `destruct_logical_spe`, `clear_spe_interrupt_status`, `get_spe_irq_outlet`, `construct_logical_spe`, `set_spe_transition_notifier`, and the type 1 teardown's regions. |
| [storage.md](storage.md) | The storage devices: `storage_read`, `storage_write`, `storage_send_device_command`, `storage_get_async_status`, the region calls, and the storage device registration. |
| [uart.md](uart.md) | The virtual UART: `read_virtual_uart`, `write_virtual_uart`, `set_virtual_uart_param`, `get_virtual_uart_param`, `configure_virtual_uart_irq`, and the dispatcher manager and system manager services. |
