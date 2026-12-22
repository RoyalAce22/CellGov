//! Handles the virtual UART to the system controller's AV manager.
//! CellGov parses PS3AV packets at dispatch and stages replies without latency.
//! Blocking readers receive bytes in park order. The event mask controls which HDMI events follow the triggering replies.
//! The `lv2_uart_get_params` console capture covers parameter reads after vsh claims the UART.
//! Console reply contents, reply timing and reader park order remain unestablished.
//! Only a passive capture of what vsh sends may settle them. The PS3 runner refuses a probe that
//! names the initialize, receive or send syscall.
//!
//! Facts: `lv2.uart.vsh_caller`, `lv2.uart.vsh_init_retries`, `lv2.uart.vsh_init_delay`, `lv2.uart.vsh_send_mode`, `lv2.uart.vsh_receive_mode`.

mod av_data;
mod cid_handlers;
mod cid_table;
mod hdmi;
mod packet;
mod reply;
mod state;
mod syscalls;

pub(crate) use state::UartState;

#[cfg(test)]
#[path = "tests/uart_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/uart_monitor_layout_tests.rs"]
mod monitor_layout_tests;

#[cfg(test)]
#[path = "tests/uart_reader_queue_tests.rs"]
mod reader_queue_tests;

#[cfg(test)]
#[path = "tests/uart_purge_tests.rs"]
mod purge_tests;
