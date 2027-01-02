//! The virtual UART of a partition: the hypercalls 162 to 166, the
//! ports of the GameOS kernel, and the lv1 services that answer the
//! partition's requests on its service ports.
//!
//! A port is a number up to [`VIRTUAL_UART_PORT_MAX`]. lv1 holds an
//! endpoint for each port, with a receive buffer, two triggers and an
//! interrupt mask. The endpoint's peer is the endpoint that the port
//! sends to.
//!
//! The facts come from the 4.93 `lv1.self` and `lv2_kernel.self`, read
//! with `cellgov dev disasm`, and from console captures. In the item docs:
//! - `+N` is the byte offset N in an object.
//! - An r3 "with rN marked" has the bit of argument register rN in its
//!   high word: bit 32 for r3, bit 33 for r4 and bit 34 for r5.
//! - "The vector's entry" is the entry of lv1's hypercall vector, which
//!   zeroes the return slots before the handler runs.
//!
//! Facts: `topic:lv1.uart`.

mod access;
mod av_audio;
mod av_display;
mod av_manager;
mod av_output;
mod av_param;
mod eeprom;
mod port;
mod service;

pub use access::*;
pub use av_audio::*;
pub use av_display::*;
pub use av_manager::*;
pub use av_output::*;
pub use av_param::*;
pub use eeprom::*;
pub use port::*;
pub use service::*;

#[cfg(test)]
#[path = "../tests/uart/uart_av_display_tests.rs"]
mod av_display_tests;

#[cfg(test)]
#[path = "../tests/uart/uart_av_manager_tests.rs"]
mod av_manager_tests;

#[cfg(test)]
#[path = "../tests/uart/uart_av_param_tests.rs"]
mod av_param_tests;

#[cfg(test)]
#[path = "../tests/uart/uart_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "../tests/uart/uart_console_tests.rs"]
mod console_tests;

#[cfg(test)]
#[path = "../tests/uart/uart_device_id_reply_console_tests.rs"]
mod device_id_reply_console_tests;

#[cfg(test)]
#[path = "../tests/uart/uart_eeprom_reply_console_tests.rs"]
mod eeprom_reply_console_tests;

#[cfg(test)]
#[path = "../tests/uart/uart_param_tests.rs"]
mod param_tests;

#[cfg(test)]
#[path = "../tests/uart/uart_param_console_tests.rs"]
mod param_console_tests;

#[cfg(test)]
#[path = "../tests/uart/uart_set_param_tests.rs"]
mod set_param_tests;

#[cfg(test)]
#[path = "../tests/uart/uart_set_param_console_tests.rs"]
mod set_param_console_tests;

#[cfg(test)]
#[path = "../tests/uart/uart_status_tests.rs"]
mod status_tests;

#[cfg(test)]
#[path = "../tests/uart/uart_read_tests.rs"]
mod read_tests;

#[cfg(test)]
#[path = "../tests/uart/uart_service_port_tests.rs"]
mod service_port_tests;

#[cfg(test)]
#[path = "../tests/uart/uart_write_tests.rs"]
mod write_tests;

#[cfg(test)]
#[path = "../tests/uart/uart_reply_tests.rs"]
mod reply_tests;

#[cfg(test)]
#[path = "../tests/uart/uart_reply_console_tests.rs"]
mod reply_console_tests;

#[cfg(test)]
#[path = "../tests/uart/uart_access_tests.rs"]
mod access_tests;

#[cfg(test)]
#[path = "../tests/uart/uart_partition_id_console_tests.rs"]
mod partition_id_console_tests;

#[cfg(test)]
#[path = "../tests/uart/uart_random_request_tests.rs"]
mod random_request_tests;

#[cfg(test)]
#[path = "../tests/uart/uart_identity_request_tests.rs"]
mod identity_request_tests;

#[cfg(test)]
#[path = "../tests/uart/uart_shadow_tests.rs"]
mod shadow_tests;

#[cfg(test)]
#[path = "../tests/uart/uart_system_manager_tests.rs"]
mod system_manager_tests;

#[cfg(test)]
#[path = "../tests/uart/uart_system_manager_reply_tests.rs"]
mod system_manager_reply_tests;

#[cfg(test)]
#[path = "../tests/uart/uart_system_manager_reply_console_tests.rs"]
mod system_manager_reply_console_tests;

#[cfg(test)]
#[path = "../tests/uart/uart_system_manager_silent_tests.rs"]
mod system_manager_silent_tests;

#[cfg(test)]
#[path = "../tests/uart/uart_system_manager_stored_reply_tests.rs"]
mod system_manager_stored_reply_tests;

#[cfg(test)]
#[path = "../tests/uart/uart_system_manager_stored_reply_console_tests.rs"]
mod system_manager_stored_reply_console_tests;
