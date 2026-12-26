//! The numbers of the network device hypercalls.

/// `net_add_multicast_address`: four inputs and no output.
/// - r3 is the id of a bus.
/// - r4 is the id of a device on that bus.
/// - r5 is a multicast MAC address in the low 48 bits. Its first byte is
///   the most significant.
/// - r6 is 0 to add the address, or 1 to receive every multicast address.
///
/// The lv1 handler [OFW-4.93 lv1 a:0x307238] reads the inputs in this
/// form; see [`crate::lv1::network`].
pub const NET_ADD_MULTICAST_ADDRESS: u64 = 185;

/// `net_remove_multicast_address`: four inputs and no output.
/// - r3 is the id of a bus.
/// - r4 is the id of a device on that bus.
/// - r5 is a multicast MAC address in the form of
///   [`NET_ADD_MULTICAST_ADDRESS`].
/// - r6 is 0 to remove the address, or 1 to remove every address.
///
/// The lv1 handler [OFW-4.93 lv1 a:0x3076DC] reads the inputs in this
/// form; see [`crate::lv1::network`].
pub const NET_REMOVE_MULTICAST_ADDRESS: u64 = 186;

/// `net_start_tx_dma`: four inputs and no output.
/// - r3 is the id of a bus.
/// - r4 is the id of a device on that bus.
/// - r5 is the bus address of the first transmit descriptor.
/// - r6 is a fourth input, which must be 0.
///
/// The lv1 handler [OFW-4.93 lv1 a:0x307498] reads the inputs in this
/// form; see [`crate::lv1::network`].
pub const NET_START_TX_DMA: u64 = 187;

/// `net_stop_tx_dma`: two inputs and no output.
/// - r3 is the id of a bus.
/// - r4 is the id of a device on that bus.
///
/// The lv1 handler [OFW-4.93 lv1 a:0x307030] reads the inputs in this
/// form; see [`crate::lv1::network`].
pub const NET_STOP_TX_DMA: u64 = 188;

/// `net_start_rx_dma`: four inputs and no output.
/// - r3 is the id of a bus.
/// - r4 is the id of a device on that bus.
/// - r5 is the bus address of the first receive descriptor.
/// - r6 is a fourth input, which must be 0.
///
/// The lv1 handler [OFW-4.93 lv1 a:0x3087CC] reads the inputs in this
/// form; see [`crate::lv1::network`].
pub const NET_START_RX_DMA: u64 = 189;

/// `net_stop_rx_dma`: two inputs and no output.
/// - r3 is the id of a bus.
/// - r4 is the id of a device on that bus.
///
/// The lv1 handler [OFW-4.93 lv1 a:0x3085C8] reads the inputs in this
/// form; see [`crate::lv1::network`].
pub const NET_STOP_RX_DMA: u64 = 190;

/// `net_set_interrupt_status_indicator`: four inputs and no output.
/// - r3 is the id of a bus.
/// - r4 is the id of a device on that bus.
/// - r5 is the logical partition address of the device's interrupt
///   status doubleword.
/// - r6 is a fourth input, which must be 0.
///
/// The lv1 handler [OFW-4.93 lv1 a:0x308204] reads the inputs in this
/// form; see [`crate::lv1::network`].
pub const NET_SET_INTERRUPT_STATUS_INDICATOR: u64 = 191;

/// `net_set_interrupt_mask`: four inputs and no output.
/// - r3 is the id of a bus.
/// - r4 is the id of a device on that bus.
/// - r5 is the device's interrupt mask.
/// - r6 is a fourth input, which must be 0.
///
/// The lv1 handler [OFW-4.93 lv1 a:0x307FE0] reads the inputs in this
/// form; see [`crate::lv1::network`].
pub const NET_SET_INTERRUPT_MASK: u64 = 193;

/// `net_control`: six inputs and two outputs.
/// - r3 is the id of a bus.
/// - r4 is the id of a device on that bus.
/// - r5 is the request code.
/// - r6 to r8 are the request's inputs.
/// - r4 and r5 return the request's outputs.
///
/// The lv1 handler [OFW-4.93 lv1 a:0x307D2C] reads the inputs in this
/// form; see [`crate::lv1::network`].
pub const NET_CONTROL: u64 = 194;

/// `net_driver_wlan_eurus_send_command`: three inputs and no output.
/// - r3 is the command code for the wireless adapter. lv1 keeps the low
///   16 bits.
/// - r4 is the size of the command record in the buffer that
///   [`NET_DRIVER_WLAN_EURUS_PROXY`] gave lv1.
/// - r5 is a third input, which must be 0.
///
/// The lv1 handler [OFW-4.93 lv1 a:0x307B48] reads the inputs in this
/// form; see [`crate::lv1::network`].
pub const NET_DRIVER_WLAN_EURUS_SEND_COMMAND: u64 = 195;

/// `net_driver_wlan_eurus_proxy`: three inputs and no output.
/// - r3 is the logical partition address of the buffer for the wireless
///   adapter's commands and events.
/// - r4 is the size of the buffer.
/// - r5 is a third input, which must be 0.
///
/// The lv1 handler [OFW-4.93 lv1 a:0x30793C] reads the inputs in this
/// form; see [`crate::lv1::network`].
pub const NET_DRIVER_WLAN_EURUS_PROXY: u64 = 196;

/// `connect_interrupt_event_receive_port`: four inputs and no output.
/// - r3 is the id of a bus.
/// - r4 is the id of a device on that bus.
/// - r5 is the id of an event receive port.
/// - r6 is a fourth input, which must be 0 for the network device.
///
/// The lv1 handler [OFW-4.93 lv1 a:0x305CF0] reads the inputs in this
/// form; see [`crate::lv1::network`].
pub const CONNECT_INTERRUPT_EVENT_RECEIVE_PORT: u64 = 197;

/// `disconnect_interrupt_event_receive_port`: four inputs and no output.
/// - r3 is the id of a bus.
/// - r4 is the id of a device on that bus.
/// - r5 is the id of an event receive port.
/// - r6 is a fourth input, which must be 0 for the network device and the
///   storage bus.
///
/// The lv1 handler [OFW-4.93 lv1 a:0x305B8C] reads the inputs in this
/// form; see [`crate::lv1::network`].
pub const DISCONNECT_INTERRUPT_EVENT_RECEIVE_PORT: u64 = 198;
