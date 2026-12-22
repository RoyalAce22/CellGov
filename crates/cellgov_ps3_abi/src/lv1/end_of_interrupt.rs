//! The end of an interrupt on a plug of a logical PPE thread:
//! - the handler of `end_of_interrupt_ext` (hypercall 30);
//! - its argument checks and the r3 of each;
//! - the port's end of interrupt, which clears the pending byte and the
//!   plug's status bit;
//! - the node list of the port, the virtual UART's node and a device
//!   interrupt's node.
//!
//! The facts come from the 4.93 `lv1.self`, decrypted offline and read
//! with `cellgov dev disasm`. The repository holds no byte of lv1, only
//! these facts.
//!
//! The handler reads three inputs and no other register:
//! - r3 is a logical PPE id;
//! - r4 is a hardware thread of that PPE;
//! - r5 is a plug number of that thread.
//!
//! The handler returns 0 in r4 to r10. It checks r3, r4 and r5 in this
//! order, and the first failure is the answer.
//!
//! For a plug that holds a live, connected and pending port, the call
//! clears the port's pending byte and the plug's bit in the thread's
//! status shadow and bitmap; see [`super::irq_plug::plug_status_bit`].
//! The next event on the port then raises the plug again; see
//! [`super::send_event`].
//!
//! The call then calls each node on the port's list at +104:
//! - A port of `construct_event_receive_port` holds no node.
//! - An irq outlet of a logical SPE holds a node; see [`super::spe`].
//! - The node of the virtual UART's outlet sends a new event on the port
//!   while a bit is set in the virtual UART's shadow.
//! - The node of a device interrupt's outlet writes the interrupt
//!   controller of the Cell's I/O interface 1, and reaches no guest
//!   memory. It sends a new event on the port while the device still
//!   requests.
//!
//! Facts: `docs/reference/facts/lv1/interrupt.md`, sections
//! `end_of_interrupt_ext`, `The end of interrupt function`,
//! `The node list of a port`, `The virtual UART's node`,
//! `A device interrupt's node` and
//! ``The 4.93 kernel's calls of `end_of_interrupt_ext` ``. The node of
//! the virtual UART's outlet is also in
//! `docs/reference/facts/lv1/uart.md`, section `The configure step`.

/// The handler of hypercall 30 in one firmware's lv1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EndOfInterruptHandler {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The address of the `end_of_interrupt_ext` handler.
    pub handler: u32,
}

/// Each firmware whose lv1 image shows the handler, ascending.
///
/// The address is the entry of hypercall 30 in the live 4.93 hypercall
/// table ([`super::table::LIVE_TABLE_HANDLERS`]).
pub const END_OF_INTERRUPT_HANDLERS: &[EndOfInterruptHandler] = &[EndOfInterruptHandler {
    firmware: "4.93",
    handler: 0x2E9710,
}];

/// The handler of the firmware version `firmware`, or `None` when no lv1
/// image read shows it.
pub fn end_of_interrupt_handler(firmware: &str) -> Option<&'static EndOfInterruptHandler> {
    END_OF_INTERRUPT_HANDLERS
        .iter()
        .find(|handler| handler.firmware == firmware)
}

/// The r3 of `end_of_interrupt_ext` for an r3 that names no live logical
/// PPE of the partition: `LV1_NO_ENTRY` (-6), with r3 marked in the high
/// word [OFW-4.93 lv1 a:0x2E98CC-0x2E98D8].
///
/// As with `connect_irq_plug_ext`, bit 32 marks r3, bit 33 r4 and bit 34
/// r5.
pub const END_OF_INTERRUPT_PPE_ID_R3: u64 = 0x0000_0001_FFFF_FFFA;

/// The r3 of `end_of_interrupt_ext` for an r4 that is not below
/// [`super::interrupt::THREADS_PER_LOGICAL_PPE`], unsigned: -6, with r4
/// marked [OFW-4.93 lv1 a:0x2E99B4-0x2E99C0] [OFW-4.93 lv1 a:0x2E9A18-0x2E9A28].
pub const END_OF_INTERRUPT_THREAD_R3: u64 = 0x0000_0002_FFFF_FFFA;

/// The r3 of `end_of_interrupt_ext` for an r5 above 0xFF, unsigned: -6,
/// with r5 marked [OFW-4.93 lv1 a:0x2E99C4-0x2E99C8] [OFW-4.93 lv1 a:0x2E9A60-0x2E9A70].
pub const END_OF_INTERRUPT_PLUG_R3: u64 = 0x0000_0004_FFFF_FFFA;

/// The r3 of `end_of_interrupt_ext` for a plug whose slot holds no port:
/// `LV1_WRONG_STATE` (-11), with r5 marked
/// [OFW-4.93 lv1 a:0x2DFEB0-0x2DFEC0] [OFW-4.93 lv1 a:0x2E99EC-0x2E99F8]
/// [OFW-4.93 lv1 a:0x2E9A2C-0x2E9A3C].
///
/// A port in a plug's slot that is not live or has no connection gives
/// the same r3. A port that CellGov holds is live, and a port in a slot
/// has a connection; see [`super::irq_plug`].
pub const END_OF_INTERRUPT_WRONG_STATE_R3: u64 = 0x0000_0004_FFFF_FFF5;

/// The r3 of `end_of_interrupt_ext` for a port whose pending byte is 0:
/// -11, zero-extended, with no argument marked
/// [OFW-4.93 lv1 a:0x2DFE34-0x2DFE38] [OFW-4.93 lv1 a:0x2E9A40-0x2E9A5C].
pub const END_OF_INTERRUPT_NOT_PENDING_R3: u64 = 0x0000_0000_FFFF_FFF5;

#[cfg(test)]
#[path = "tests/end_of_interrupt_tests.rs"]
mod tests;
