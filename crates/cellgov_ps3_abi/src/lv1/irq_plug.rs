//! The IRQ plug of a logical PPE thread:
//! - the handler of `connect_irq_plug_ext` (hypercall 12);
//! - its argument checks and the r3 of each;
//! - the plug table that lv1 keeps for each thread;
//! - what lv1 writes when it connects a port to a plug;
//! - the handler of `disconnect_irq_plug_ext` (hypercall 17), its checks
//!   and what it writes.
//!
//! The facts come from the 4.93 `lv1.self`, decrypted offline and read
//! with `cellgov dev disasm`. The repository holds no byte of lv1, only
//! these facts.
//!
//! The handler reads five inputs and no other register:
//! - r3 is a logical PPE id;
//! - r4 is a hardware thread of that PPE;
//! - r5 is a plug number of that thread;
//! - r6 is the id of an event receive port, or of an irq outlet of a
//!   logical SPE, which lv1 constructs as a port; see [`super::spe`];
//! - r7 must be 0.
//!
//! The handler returns 0 in r4 to r10. lv1 does not compare r4 with the
//! calling thread.
//!
//! lv1 keeps a plug table for each hardware thread. The table holds a
//! slot for each plug, which holds the port connected to the plug or 0.
//!
//! A successful connect stores the port in the plug's slot. It stores the
//! plug table at +128 of the port and the plug at +144. It then sets the
//! plug's bit for a pending port, and clears the bit for any other port;
//! see [`plug_status_bit`]. A connect that fails changes no slot. A port
//! that is already connected keeps its connection at +128 and its plug at
//! +144. A failure at the table check or the slot check clears +128 of
//! the port again, and leaves the new plug at +144.
//!
//! `disconnect_irq_plug_ext` reads r3, r4 and r5 as hypercall 12 does,
//! and no other register. It checks r3, r4 and r5 with the r3 values of
//! hypercall 12, then checks the plug's slot ([`IRQ_PLUG_FREE_R3`]). It
//! returns 0 in r4 to r10. A successful disconnect clears the plug's bit
//! and the slot, and stores 0 at +128 of the port. It leaves the plug at
//! +144. Each check of the disconnect step on the port and the table
//! passes for each port in a slot, and the step releases no object.
//!
//! Facts: `docs/reference/facts/lv1/interrupt.md`, sections
//! `connect_irq_plug_ext`, `The plug table`, `The connect step`,
//! ``The 4.93 kernel's call of `connect_irq_plug_ext` ``,
//! `disconnect_irq_plug_ext`, `The disconnect step` and
//! ``The 4.93 kernel's call of `disconnect_irq_plug_ext` ``.

/// The handlers of hypercalls 12 and 17 in one firmware's lv1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IrqPlugHandler {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The address of the `connect_irq_plug_ext` handler.
    pub handler: u32,
    /// The address of the `disconnect_irq_plug_ext` handler.
    pub disconnect: u32,
}

/// Each firmware whose lv1 image shows the handlers, ascending.
///
/// The addresses are the entries of hypercalls 12 and 17 in the live 4.93
/// hypercall table ([`super::table::LIVE_TABLE_HANDLERS`]).
pub const IRQ_PLUG_HANDLERS: &[IrqPlugHandler] = &[IrqPlugHandler {
    firmware: "4.93",
    handler: 0x2E9DA8,
    disconnect: 0x2E9A74,
}];

/// The handler of the firmware version `firmware`, or `None` when no lv1
/// image read shows it.
pub fn irq_plug_handler(firmware: &str) -> Option<&'static IrqPlugHandler> {
    IRQ_PLUG_HANDLERS
        .iter()
        .find(|handler| handler.firmware == firmware)
}

/// The plugs of one hardware thread. The handler refuses an r5 above
/// 0xFF, unsigned [OFW-4.93 lv1 a:0x2EA074-0x2EA078].
pub const IRQ_PLUGS_PER_THREAD: u64 = 256;

/// The status doubleword that holds the bit of `plug`, and the mask of
/// that bit.
///
/// lv1 takes doubleword plug / 64 and bit 63 - plug % 64, with bit 0 the
/// least significant [OFW-4.93 lv1 a:0x2C3794-0x2C37BC]. So plug 0 is the
/// most significant bit of the first doubleword. lv1 sets and clears this
/// bit in the thread's status shadow. It copies the shadow doubleword to
/// the thread's registered bitmap, or to its own doublewords when the
/// thread registered none.
///
/// Facts: `docs/reference/facts/lv1/interrupt.md`, sections
/// `The clear function`, `The raise function` and
/// `The plug's status bit`.
pub const fn plug_status_bit(plug: u8) -> (u64, u64) {
    let plug = plug as u64;
    (plug / 64, 1 << (63 - plug % 64))
}

/// The r3 of `connect_irq_plug_ext` for an r3 that names no live logical
/// PPE of the partition: `LV1_NO_ENTRY` (-6), with r3 marked in the high
/// word [OFW-4.93 lv1 a:0x2E9F74-0x2E9F80].
///
/// As with `allocate_memory`, bit 32 marks r3, bit 33 r4, bit 34 r5,
/// bit 35 r6 and bit 36 r7. The handler checks the arguments in this
/// order, and the first failure is the answer:
/// 1. the logical PPE id in r3: the object's class and its state word at
///    +188, which must be 1;
/// 2. the thread in r4, [`IRQ_PLUG_THREAD_R3`];
/// 3. the plug in r5, [`IRQ_PLUG_PLUG_R3`];
/// 4. r7, [`IRQ_PLUG_R7_R3`];
/// 5. the port in r6, [`IRQ_PLUG_PORT_R3`];
/// 6. the port's connection, [`IRQ_PLUG_PORT_CONNECTED_R3`];
/// 7. the plug's slot, [`IRQ_PLUG_IN_USE_R3`].
///
/// Facts: `docs/reference/facts/lv1/interrupt.md`, sections
/// `connect_irq_plug_ext` and `The connect step`.
pub const IRQ_PLUG_PPE_ID_R3: u64 = 0x0000_0001_FFFF_FFFA;

/// The r3 of `connect_irq_plug_ext` for an r4 that is not below
/// [`super::interrupt::THREADS_PER_LOGICAL_PPE`], unsigned: -6, with r4
/// marked [OFW-4.93 lv1 a:0x2EA064-0x2EA070] [OFW-4.93 lv1 a:0x2EA348-0x2EA354].
pub const IRQ_PLUG_THREAD_R3: u64 = 0x0000_0002_FFFF_FFFA;

/// The r3 of `connect_irq_plug_ext` for an r5 that is not below
/// [`IRQ_PLUGS_PER_THREAD`]: -6, with r5 marked
/// [OFW-4.93 lv1 a:0x2EA334-0x2EA340].
pub const IRQ_PLUG_PLUG_R3: u64 = 0x0000_0004_FFFF_FFFA;

/// The r3 of `connect_irq_plug_ext` for a nonzero r7: -6, with r7 marked
/// [OFW-4.93 lv1 a:0x2EA07C-0x2EA080] [OFW-4.93 lv1 a:0x2EA320-0x2EA32C].
pub const IRQ_PLUG_R7_R3: u64 = 0x0000_0010_FFFF_FFFA;

/// The r3 of `connect_irq_plug_ext` for an r6 that names no event receive
/// port and no irq outlet: -6, with r6 marked
/// [OFW-4.93 lv1 a:0x2EA19C-0x2EA1A8].
///
/// The handler returns this r3 in these cases:
/// - The object table holds no object of the port class at r6.
/// - The port's byte at +148 is 0.
///
/// Facts: `docs/reference/facts/lv1/interrupt.md`, section
/// `connect_irq_plug_ext`.
pub const IRQ_PLUG_PORT_R3: u64 = 0x0000_0008_FFFF_FFFA;

/// The r3 of `connect_irq_plug_ext` for a port that is already connected:
/// `LV1_WRONG_STATE` (-11), with r6 marked
/// [OFW-4.93 lv1 a:0x2DFBB8] [OFW-4.93 lv1 a:0x2EA2B0-0x2EA2CC].
pub const IRQ_PLUG_PORT_CONNECTED_R3: u64 = 0x0000_0008_FFFF_FFF5;

/// The r3 of `connect_irq_plug_ext` for a plug whose slot already holds a
/// port: -11, with r5 marked [OFW-4.93 lv1 a:0x2EA238-0x2EA244]
/// [OFW-4.93 lv1 a:0x2EA2D4-0x2EA2E0].
pub const IRQ_PLUG_IN_USE_R3: u64 = 0x0000_0004_FFFF_FFF5;

/// The r3 of `disconnect_irq_plug_ext` for a plug whose slot holds no
/// port: -11, with r5 marked [OFW-4.93 lv1 a:0x2E9D4C-0x2E9D58]
/// [OFW-4.93 lv1 a:0x2E9D80-0x2E9D8C].
///
/// Facts: `docs/reference/facts/lv1/interrupt.md`, section
/// `The disconnect step`.
pub const IRQ_PLUG_FREE_R3: u64 = 0x0000_0004_FFFF_FFF5;

#[cfg(test)]
#[path = "tests/irq_plug_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/irq_plug_disconnect_tests.rs"]
mod disconnect_tests;
