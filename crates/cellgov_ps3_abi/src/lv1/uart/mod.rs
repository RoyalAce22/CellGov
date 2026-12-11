//! The virtual UART of a partition: the hypercalls 162 to 166, the
//! ports of the GameOS kernel, and the two lv1 services that answer the
//! kernel's requests on its service ports.
//!
//! A port is a number up to [`VIRTUAL_UART_PORT_MAX`]. lv1 holds an
//! endpoint for each port, with a receive buffer, two triggers and an
//! interrupt mask. The endpoint's peer is the endpoint that the port
//! sends to. lv1 computes the port's interrupt status from the two
//! buffers and the triggers, and raises the partition's virtual UART
//! interrupt through one irq outlet.
//!
//! A service request is a 16-byte header and the request bytes that the
//! header counts. The service replies with a header and the reply bytes.
//! The system manager (port 2) and the dispatcher manager (port 10) each
//! have their own header form.
//!
//! The items, by group:
//! - `configure_virtual_uart_irq` (166): [`VIRTUAL_UART_IRQ_HANDLERS`],
//!   the checks from [`VIRTUAL_UART_IRQ_ADDRESS_MAX`], the r3 values from
//!   [`CONFIGURE_VIRTUAL_UART_IRQ_NO_REGION_R3`], and the kernel's outlet
//!   in [`GAME_OS_VIRTUAL_UART_IRQ_CALLS`].
//! - `get_virtual_uart_param` (165): [`VIRTUAL_UART_PARAM_HANDLERS`], the
//!   parameter ids from [`VIRTUAL_UART_PARAM_MAX`], and the kernel's
//!   ports in [`GAME_OS_VIRTUAL_UART_PORTS`].
//! - `set_virtual_uart_param` (164): [`VIRTUAL_UART_SET_PARAM_HANDLERS`],
//!   the triggers and the mask from [`VIRTUAL_UART_PARAM_TX_TRIGGER`],
//!   and the status from [`virtual_uart_status`].
//! - `read_virtual_uart` (162) and `write_virtual_uart` (163):
//!   [`VIRTUAL_UART_READ_HANDLERS`], [`VIRTUAL_UART_WRITE_HANDLERS`], and
//!   the r3 values from [`READ_VIRTUAL_UART_NO_PORT_R3`] and
//!   [`WRITE_VIRTUAL_UART_NO_PORT_R3`].
//! - The service ports: [`GAME_OS_SERVICE_PORTS`].
//! - The dispatcher manager: the header from
//!   [`DISPATCHER_HEADER_BYTES`], and the replies in
//!   [`GAME_OS_DISPATCHER_REPLIES`],
//!   [`GAME_OS_RANDOM_DISPATCHER_REQUESTS`] and
//!   [`GAME_OS_IDENTITY_DISPATCHER_REQUESTS`].
//! - The system manager: the header from
//!   [`SYSTEM_MANAGER_HEADER_BYTES`], and the replies in
//!   [`GAME_OS_SYSTEM_MANAGER_REPLIES`].
//!
//! The facts come from the 4.93 `lv1.self` and `lv2_kernel.self`, read
//! with `cellgov dev disasm`, and from console captures. The item docs
//! keep the firmware readings behind each value, with these conventions:
//! - `+N` is the byte offset N in an object.
//! - An r3 "with rN marked" has the bit of argument register rN in its
//!   high word: bit 32 for r3, bit 33 for r4 and bit 34 for r5.
//! - "The vector's entry" is the entry of lv1's hypercall vector, which
//!   zeroes the return slots before the handler runs.

mod port;
mod service;

pub use port::*;
pub use service::*;

#[cfg(test)]
#[path = "../tests/uart_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "../tests/uart_console_tests.rs"]
mod console_tests;

#[cfg(test)]
#[path = "../tests/uart_param_tests.rs"]
mod param_tests;

#[cfg(test)]
#[path = "../tests/uart_param_console_tests.rs"]
mod param_console_tests;

#[cfg(test)]
#[path = "../tests/uart_set_param_tests.rs"]
mod set_param_tests;

#[cfg(test)]
#[path = "../tests/uart_set_param_console_tests.rs"]
mod set_param_console_tests;

#[cfg(test)]
#[path = "../tests/uart_status_tests.rs"]
mod status_tests;

#[cfg(test)]
#[path = "../tests/uart_read_tests.rs"]
mod read_tests;

#[cfg(test)]
#[path = "../tests/uart_service_port_tests.rs"]
mod service_port_tests;

#[cfg(test)]
#[path = "../tests/uart_write_tests.rs"]
mod write_tests;

#[cfg(test)]
#[path = "../tests/uart_reply_tests.rs"]
mod reply_tests;

#[cfg(test)]
#[path = "../tests/uart_reply_console_tests.rs"]
mod reply_console_tests;

#[cfg(test)]
#[path = "../tests/uart_random_request_tests.rs"]
mod random_request_tests;

#[cfg(test)]
#[path = "../tests/uart_identity_request_tests.rs"]
mod identity_request_tests;

#[cfg(test)]
#[path = "../tests/uart_shadow_tests.rs"]
mod shadow_tests;

#[cfg(test)]
#[path = "../tests/uart_system_manager_tests.rs"]
mod system_manager_tests;

#[cfg(test)]
#[path = "../tests/uart_system_manager_reply_tests.rs"]
mod system_manager_reply_tests;

#[cfg(test)]
#[path = "../tests/uart_system_manager_reply_console_tests.rs"]
mod system_manager_reply_console_tests;

#[cfg(test)]
#[path = "../tests/uart_system_manager_stored_reply_tests.rs"]
mod system_manager_stored_reply_tests;

#[cfg(test)]
#[path = "../tests/uart_system_manager_stored_reply_console_tests.rs"]
mod system_manager_stored_reply_console_tests;
