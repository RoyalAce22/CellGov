//! The numbers of the interrupt delivery hypercalls.

/// `pause`: one input and no output. r3 is the mode, which says whether
/// a decrementer interrupt wakes the thread.
///
/// Linux `arch/powerpc/platforms/ps3/setup.c`, `ps3_power_save`, makes
/// the call in this form. The lv1 handler [OFW-4.93 lv1 a:0x2EB618] reads
/// the input in this form; see [`crate::lv1::pause`].
pub const PAUSE: u64 = 9;

/// `configure_irq_state_bitmap`: register the interrupt state bitmap of
/// one hardware thread of a logical PPE.
///
/// The inputs:
/// - r3 is the logical PPE id.
/// - r4 is the hardware thread.
/// - r5 is the bitmap's logical partition address.
///
/// There is no output. Linux `arch/powerpc/platforms/ps3/interrupt.c`,
/// `ps3_init_IRQ`, makes the call in this form. The lv1 handler
/// [OFW-4.93 lv1 a:0x2EA35C] reads the inputs in this form; see
/// [`crate::lv1::interrupt`].
pub const CONFIGURE_IRQ_STATE_BITMAP: u64 = 11;

/// `connect_irq_plug_ext`: five inputs and no output.
/// - r3 is the logical PPE id.
/// - r4 is the hardware thread.
/// - r5 is the plug.
/// - r6 is the id of the event receive port.
/// - r7 is 0.
///
/// Linux `arch/powerpc/platforms/ps3/interrupt.c`, `ps3_irq_plug_setup`,
/// makes the call in this form. The lv1 handler [OFW-4.93 lv1 a:0x2E9DA8]
/// reads the inputs in this form; see [`crate::lv1::irq_plug`].
pub const CONNECT_IRQ_PLUG_EXT: u64 = 12;

/// `disconnect_irq_plug_ext`: no output, and these inputs:
/// - r3 is the logical PPE id.
/// - r4 is the hardware thread.
/// - r5 is the plug.
///
/// The `LV1_CALL` row of Linux `lv1call.h` gives the three inputs. The
/// lv1 handler [OFW-4.93 lv1 a:0x2E9A74] reads them in this form; see
/// [`crate::lv1::irq_plug`].
pub const DISCONNECT_IRQ_PLUG_EXT: u64 = 17;

/// `construct_event_receive_port`: no input, and the new port's id in
/// r4. Linux `arch/powerpc/platforms/ps3/interrupt.c`,
/// `ps3_event_receive_port_setup`, makes the call in this form and names
/// the output the outlet. The lv1 handler [OFW-4.93 lv1 a:0x2EF424]
/// writes the output in this form; see [`crate::lv1::event_port`].
pub const CONSTRUCT_EVENT_RECEIVE_PORT: u64 = 18;

/// `destruct_event_receive_port`: one input and no output. r3 is the id
/// of an event receive port that `construct_event_receive_port`
/// constructed.
///
/// The `LV1_CALL` row of Linux `lv1call.h` gives the one input. The lv1
/// handler [OFW-4.93 lv1 a:0x2EF31C] reads it in this form; see
/// [`crate::lv1::event_port`].
pub const DESTRUCT_EVENT_RECEIVE_PORT: u64 = 19;

/// `send_event_locally`: one input and no output. r3 is the id of an
/// event receive port.
///
/// The lv1 handler [OFW-4.93 lv1 a:0x2EF530] reads the input in this
/// form; see [`crate::lv1::send_event`].
pub const SEND_EVENT_LOCALLY: u64 = 24;

/// `end_of_interrupt_ext`: three inputs and no output.
/// - r3 is the logical PPE id.
/// - r4 is the hardware thread.
/// - r5 is the plug.
///
/// Linux `arch/powerpc/platforms/ps3/interrupt.c`, `ps3_chip_eoi`, makes
/// the call in this form. The lv1 handler [OFW-4.93 lv1 a:0x2E9710] reads
/// the inputs in this form; see [`crate::lv1::end_of_interrupt`].
pub const END_OF_INTERRUPT_EXT: u64 = 30;

/// `did_update_interrupt_mask`: two inputs and no output.
/// - r3 is the logical PPE id.
/// - r4 is the hardware thread whose interrupt mask changed.
///
/// Linux `arch/powerpc/platforms/ps3/interrupt.c`, `ps3_chip_mask`, makes
/// the call in this form after it changes the mask of its bitmap. The lv1
/// handler [OFW-4.93 lv1 a:0x2E9354] reads the inputs in this form; see
/// [`crate::lv1::interrupt_mask`].
pub const DID_UPDATE_INTERRUPT_MASK: u64 = 31;

/// `construct_io_irq_outlet`: one input, and the new outlet's id in r4.
/// r3 is the interrupt id of a device.
///
/// Linux `arch/powerpc/platforms/ps3/interrupt.c`, `ps3_io_irq_setup`,
/// makes the call in this form. The lv1 handler [OFW-4.93 lv1 a:0x2C0604]
/// reads the input and writes the output in this form; see
/// [`crate::lv1::io_irq_outlet`].
pub const CONSTRUCT_IO_IRQ_OUTLET: u64 = 120;

/// `destruct_io_irq_outlet`: one input and no output. r3 is the id of an
/// irq outlet that `construct_io_irq_outlet` constructed.
///
/// The `LV1_CALL` row of Linux `lv1call.h` gives the one input. The lv1
/// handler [OFW-4.93 lv1 a:0x2BFC70] reads it in this form; see
/// [`crate::lv1::io_irq_outlet`].
pub const DESTRUCT_IO_IRQ_OUTLET: u64 = 121;
