//! The event that a partition sends on one of its event receive ports:
//! - the handler of `send_event_locally` (hypercall 24);
//! - the objects that it accepts, and the r3 of a failed lookup;
//! - what lv1 does to the port, and to the thread whose plug holds it.
//!
//! The facts come from the 4.93 `lv1.self`, decrypted offline and read
//! with `cellgov dev disasm`. The repository holds no byte of lv1, only
//! these facts.
//!
//! The handler reads one input, r3, the id of an event receive port. It
//! returns 0 in r4 to r10.
//!
//! Only a port of `construct_event_receive_port` passes the lookup of r3;
//! see [`super::event_port`]. An irq outlet and a logical SPE fail it, and
//! get [`SEND_EVENT_NO_ENTRY_R3`].
//!
//! For a live port whose pending byte is clear, the call sets the pending
//! byte. For a connected port it then raises the plug's bit in the
//! thread's status shadow and bitmap, as
//! [`super::irq_plug::plug_status_bit`] gives it. A paused thread whose
//! mask holds the bit wakes; see [`super::pause`]. A call for a port whose
//! pending byte is set changes nothing and returns 0.
//!
//! The 4.93 kernel passes the port at +0x38 of a hardware thread's
//! record; see [`super::event_port::RECORD_PORT_CAPTURE`].
//!
//! Facts: `docs/reference/facts/lv1/interrupt.md`, sections
//! `send_event_locally`, `The event function`, `The raise function`,
//! ``The raise of `send_event_locally` `` and
//! ``The 4.93 kernel's call of `send_event_locally` ``. The word that
//! each irq outlet holds at +136 is in section
//! `destruct_event_receive_port`. The external
//! interrupt that lv1 raises on the return is in
//! `docs/reference/facts/lv1/dispatch.md`, section
//! `The external interrupt raise`.

/// The handler of hypercall 24 in one firmware's lv1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SendEventHandler {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The address of the `send_event_locally` handler.
    pub handler: u32,
}

/// Each firmware whose lv1 image shows the handler, ascending.
///
/// The address is the entry of hypercall 24 in the live 4.93 hypercall
/// table ([`super::table::LIVE_TABLE_HANDLERS`]).
pub const SEND_EVENT_HANDLERS: &[SendEventHandler] = &[SendEventHandler {
    firmware: "4.93",
    handler: 0x2EF530,
}];

/// The handler of the firmware version `firmware`, or `None` when no lv1
/// image read shows it.
pub fn send_event_handler(firmware: &str) -> Option<&'static SendEventHandler> {
    SEND_EVENT_HANDLERS
        .iter()
        .find(|handler| handler.firmware == firmware)
}

/// The r3 of `send_event_locally` for an r3 that names no event receive
/// port of the partition: `LV1_NO_ENTRY` (-6), with r3 marked in the high
/// word [OFW-4.93 lv1 a:0x2E27EC-0x2E27F8].
///
/// As with `allocate_memory`, bit 32 marks r3.
pub const SEND_EVENT_NO_ENTRY_R3: u64 = 0x0000_0001_FFFF_FFFA;

#[cfg(test)]
#[path = "tests/send_event_tests.rs"]
mod tests;
