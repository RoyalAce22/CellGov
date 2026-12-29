//! Packet layouts and command ids for lv1's AV manager over virtual UART.
//!
//! A `vsh/module/vsh.self` tag cites code that stores or tests a value, and "vsh" is that program.
//! An `lv1` tag cites code of the AV manager.
//! Values marked unestablished lack a direct AV manager observation.
//! The `lv2_uart_get_params` capture establishes the ring sizes.
//!
//! Facts: `topic:ps3av_packet_layout`.

/// Bytes the RX (reply) ring holds.
pub const PS3AV_RX_BUF_SIZE: usize = 0x800;

/// Bytes the TX ring holds. CellGov refuses a larger send in whole-buffer mode.
pub const PS3AV_TX_BUF_SIZE: usize = 0x800;

/// Largest buffer either direction accepts in one syscall.
/// Unestablished: vsh never calls `sys_uart_get_params` and never sends
/// near this size.
pub const SYS_UART_MAX_TRANSFER: u64 = 0x20000;

/// Bytes a big-op transfer moves per chunk; a non-blocking send whose
/// first chunk does not fit the TX ring reports that chunk's size.
/// Unestablished: vsh uses no big-op send.
pub const SYS_UART_CHUNK: u64 = 0x1000;

/// Protocol version every command header must carry. The header routine
/// of vsh stores it as the first `u16` of every command
/// [OFW-4.93 vsh/module/vsh.self a:0x5DABE0-0x5DABE8].
pub const PS3AV_VERSION: u16 = 0x205;

/// `mode` for `sys_uart_receive` / `sys_uart_send`: transfer without
/// blocking, in 4 KiB chunks. vsh never passes it.
pub const SYS_UART_MODE_NOT_BLOCKING_BIG_OP: u32 = 0;
/// `mode`: block until the whole transfer completes. vsh receives (368)
/// in this mode [OFW-4.93 vsh/module/vsh.self a:0x5DEDB0-0x5DEDBC].
pub const SYS_UART_MODE_BLOCKING_BIG_OP: u32 = 1;
/// `mode` (send only): accept the buffer whole or refuse it. vsh sends
/// (369) in this mode and treats a short count as a failure
/// [OFW-4.93 vsh/module/vsh.self a:0x5DED64-0x5DED94].
pub const SYS_UART_MODE_NOT_BLOCKING_OP: u32 = 2;

/// Size of the command header in bytes.
///
/// The command's encoded length excludes the first four bytes of the header.
///
/// Facts: `lv2.uart.command_length`.
pub const PS3AV_HEADER_LEN: usize = 8;
/// Reply header: the command header plus a `status u32`. vsh reads the
/// status at +8 [OFW-4.93 vsh/module/vsh.self a:0x5DAB8C] and a reply
/// body from +12 [OFW-4.93 vsh/module/vsh.self a:0x5E0130].
pub const PS3AV_REPLY_HEADER_LEN: usize = 12;
/// Set on a reply's cid. vsh matches a reply to its command by the cid
/// with this bit cleared [OFW-4.93 vsh/module/vsh.self a:0x5DC40C-0x5DC424].
pub const PS3AV_REPLY_BIT: u32 = 0x8000_0000;
/// `length` value the AV manager treats as a corrupt packet
/// [OFW-4.93 lv1 a:0x43A5BC-0x43A5F0]. vsh neither sends nor tests it.
///
/// Facts: `lv1.uart.av_manager.length_wrap`.
pub const PS3AV_LENGTH_POISON: u16 = 0xFFFC;
/// cid the corrupt-packet reply carries [OFW-4.93 lv1 a:0x43A5E0-0x43A5E8].
pub const PS3AV_CID_POISON_REPLY: u32 = 0xDEAD;

// Command ids. vsh builds a command with each id below, except where a
// line says otherwise. The names are not in the firmware; each is the
// name the id carries elsewhere.
// - The table of command objects in vsh holds most ids
//   [OFW-4.93 vsh/module/vsh.self a:0x5D760C-0x5D7DD4].
// - A routine builds `AV_SET_CC_CODE`
//   [OFW-4.93 vsh/module/vsh.self a:0x5E2608-0x5E2610].
// - A routine computes `AUDIO_INACTIVE` from `AUDIO_ACTIVE`
//   [OFW-4.93 vsh/module/vsh.self a:0x5E524C-0x5E5280].

/// PS3AV command id `AV_INIT`.
pub const PS3AV_CID_AV_INIT: u32 = 0x0000_0001;
/// PS3AV command id `AV_FIN`.
pub const PS3AV_CID_AV_FIN: u32 = 0x0000_0002;
/// PS3AV command id `AV_GET_HW_CONF`.
pub const PS3AV_CID_AV_GET_HW_CONF: u32 = 0x0000_0003;
/// PS3AV command id `AV_GET_MONITOR_INFO`.
pub const PS3AV_CID_AV_GET_MONITOR_INFO: u32 = 0x0000_0004;
/// PS3AV command id `AV_GET_BKSV_LIST`.
pub const PS3AV_CID_AV_GET_BKSV_LIST: u32 = 0x0000_0005;
/// PS3AV command id `AV_ENABLE_EVENT`.
pub const PS3AV_CID_AV_ENABLE_EVENT: u32 = 0x0000_0006;
/// PS3AV command id `AV_DISABLE_EVENT`.
pub const PS3AV_CID_AV_DISABLE_EVENT: u32 = 0x0000_0007;
/// PS3AV command id `AV_GET_PORT_STATE`.
pub const PS3AV_CID_AV_GET_PORT_STATE: u32 = 0x0000_0009;
/// PS3AV command id `AV_TV_MUTE`.
pub const PS3AV_CID_AV_TV_MUTE: u32 = 0x0000_000A;
/// PS3AV command id `AV_NULL_CMD`. Unestablished: vsh never builds it.
pub const PS3AV_CID_AV_NULL_CMD: u32 = 0x0000_000B;
/// PS3AV command id `AV_GET_AKSV`.
pub const PS3AV_CID_AV_GET_AKSV: u32 = 0x0000_000C;
/// PS3AV command id `AV_VIDEO_MUTE`.
pub const PS3AV_CID_AV_VIDEO_MUTE: u32 = 0x0001_0002;
/// PS3AV command id `AV_VIDEO_DISABLE_SIG`.
pub const PS3AV_CID_AV_VIDEO_DISABLE_SIG: u32 = 0x0001_0003;
/// PS3AV command id `AV_VIDEO_YTRAPCONTROL`.
pub const PS3AV_CID_AV_VIDEO_YTRAPCONTROL: u32 = 0x0001_0004;
/// PS3AV command id `AV_AUDIO_MUTE`.
pub const PS3AV_CID_AV_AUDIO_MUTE: u32 = 0x0002_0002;
/// PS3AV command id `AV_ACP_CTRL`.
pub const PS3AV_CID_AV_ACP_CTRL: u32 = 0x0002_0003;
/// PS3AV command id `AV_SET_ACP_PACKET`.
pub const PS3AV_CID_AV_SET_ACP_PACKET: u32 = 0x0002_0004;
/// PS3AV command id `AV_ADD_SIGNAL_CTL`.
pub const PS3AV_CID_AV_ADD_SIGNAL_CTL: u32 = 0x0003_0001;
/// PS3AV command id `AV_SET_CC_CODE`.
pub const PS3AV_CID_AV_SET_CC_CODE: u32 = 0x0003_0002;
/// PS3AV command id `AV_SET_CGMS_WSS`.
pub const PS3AV_CID_AV_SET_CGMS_WSS: u32 = 0x0003_0003;
/// PS3AV command id `AV_SET_MACROVISION`.
pub const PS3AV_CID_AV_SET_MACROVISION: u32 = 0x0003_0004;
/// PS3AV command id `AV_HDMI_MODE`.
pub const PS3AV_CID_AV_HDMI_MODE: u32 = 0x0004_0001;
/// PS3AV command id `AV_CEC_MESSAGE`. 4.93 only; variable length.
pub const PS3AV_CID_AV_CEC_MESSAGE: u32 = 0x000A_0001;
/// PS3AV command id `AV_GET_CEC_CONFIG`. 4.93 only; header alone.
pub const PS3AV_CID_AV_GET_CEC_CONFIG: u32 = 0x000A_0002;
/// PS3AV command id `AV_UNK11`. 4.93 only; variable length.
pub const PS3AV_CID_AV_UNK11: u32 = 0x000A_0003;
/// PS3AV command id `AV_UNK12`. 4.93 only; 12 bytes.
pub const PS3AV_CID_AV_UNK12: u32 = 0x000A_0004;
/// PS3AV command id `VIDEO_INIT`.
pub const PS3AV_CID_VIDEO_INIT: u32 = 0x0100_0001;
/// PS3AV command id `VIDEO_MODE`.
pub const PS3AV_CID_VIDEO_MODE: u32 = 0x0100_0002;
/// PS3AV command id `VIDEO_ROUTE`.
pub const PS3AV_CID_VIDEO_ROUTE: u32 = 0x0100_0003;
/// PS3AV command id `VIDEO_FORMAT`.
pub const PS3AV_CID_VIDEO_FORMAT: u32 = 0x0100_0004;
/// PS3AV command id `VIDEO_PITCH`.
pub const PS3AV_CID_VIDEO_PITCH: u32 = 0x0100_0005;
/// PS3AV command id `VIDEO_GET_HW_CONF`.
pub const PS3AV_CID_VIDEO_GET_HW_CONF: u32 = 0x0100_0006;
/// PS3AV command id `VIDEO_GET_REG`. Unestablished: vsh never builds
/// it.
pub const PS3AV_CID_VIDEO_GET_REG: u32 = 0x0100_0008;
/// PS3AV command id `AUDIO_INIT`.
pub const PS3AV_CID_AUDIO_INIT: u32 = 0x0200_0001;
/// PS3AV command id `AUDIO_MODE`.
pub const PS3AV_CID_AUDIO_MODE: u32 = 0x0200_0002;
/// PS3AV command id `AUDIO_MUTE`.
pub const PS3AV_CID_AUDIO_MUTE: u32 = 0x0200_0003;
/// PS3AV command id `AUDIO_ACTIVE`.
pub const PS3AV_CID_AUDIO_ACTIVE: u32 = 0x0200_0004;
/// PS3AV command id `AUDIO_INACTIVE`.
pub const PS3AV_CID_AUDIO_INACTIVE: u32 = 0x0200_0005;
/// PS3AV command id `AUDIO_SPDIF_BIT`.
pub const PS3AV_CID_AUDIO_SPDIF_BIT: u32 = 0x0200_0006;
/// PS3AV command id `AUDIO_CTRL`.
pub const PS3AV_CID_AUDIO_CTRL: u32 = 0x0200_0007;
/// PS3AV command id `AVB_PARAM`.
pub const PS3AV_CID_AVB_PARAM: u32 = 0x0400_0001;

// Events. vsh sends any cid whose top byte is 0x10 down its event path
// [OFW-4.93 vsh/module/vsh.self a:0x5DC05C-0x5DC084]. It compares only
// PLUGGED. The other event ids are unestablished.

/// Event the AV manager pushes into the stream: `UNPLUGGED`.
pub const PS3AV_CID_EVENT_UNPLUGGED: u32 = 0x1000_0001;
/// Event the AV manager pushes into the stream: `PLUGGED`. vsh compares
/// it exactly and reads the event's monitor info from +8
/// [OFW-4.93 vsh/module/vsh.self a:0x5DB454-0x5DB498].
pub const PS3AV_CID_EVENT_PLUGGED: u32 = 0x1000_0002;
/// Event the AV manager pushes into the stream: `HDCP_DONE`.
pub const PS3AV_CID_EVENT_HDCP_DONE: u32 = 0x1000_0003;
/// Event the AV manager pushes into the stream: `HDCP_FAIL`.
pub const PS3AV_CID_EVENT_HDCP_FAIL: u32 = 0x1000_0004;
/// Event the AV manager pushes into the stream: `HDCP_REAUTH`.
pub const PS3AV_CID_EVENT_HDCP_REAUTH: u32 = 0x1000_0005;
/// Event the AV manager pushes into the stream: `HDCP_ERROR`.
pub const PS3AV_CID_EVENT_HDCP_ERROR: u32 = 0x1000_0006;
/// OR-ed into an event cid when it concerns the second HDMI port.
/// Unestablished: vsh compares PLUGGED exactly and ignores a descriptor
/// whose port byte is not 0.
pub const PS3AV_CID_EVENT_HDMI_1_BIT: u32 = 0x0001_0000;

// Reply status codes. vsh's status routine handles 0 to 0x13, maps any
// higher status to one error, and takes SUCCESS and NO_SEL both as
// success [OFW-4.93 vsh/module/vsh.self a:0x5DAA50-0x5DAB74]. It groups
// the rest as follows:
// - RECEIVE_VUART_ERROR and SYSCON_COMMUNICATE_FAIL share an error;
// - so do FAILURE and UNSUPPORTED_COMMAND;
// - so do INVALID_VIDEO_PARAM and INVALID_AV_PARAM;
// - so do INVALID_AUDIO_PARAM and UNSUPPORTED_HDMI_MODE;
// - every other status has its own.
// That fixes the range and the grouping; the names are inferred from it.

/// Reply status `SUCCESS`.
pub const PS3AV_STATUS_SUCCESS: u32 = 0x00;
/// Reply status `RECEIVE_VUART_ERROR`.
pub const PS3AV_STATUS_RECEIVE_VUART_ERROR: u32 = 0x01;
/// Reply status `SYSCON_COMMUNICATE_FAIL`.
pub const PS3AV_STATUS_SYSCON_COMMUNICATE_FAIL: u32 = 0x02;
/// Reply status `INVALID_COMMAND`.
pub const PS3AV_STATUS_INVALID_COMMAND: u32 = 0x03;
/// Reply status `INVALID_PORT`.
pub const PS3AV_STATUS_INVALID_PORT: u32 = 0x04;
/// Reply status `INVALID_VID`.
pub const PS3AV_STATUS_INVALID_VID: u32 = 0x05;
/// Reply status `INVALID_COLOR_SPACE`.
pub const PS3AV_STATUS_INVALID_COLOR_SPACE: u32 = 0x06;
/// Reply status `INVALID_FS`.
pub const PS3AV_STATUS_INVALID_FS: u32 = 0x07;
/// Reply status `INVALID_AUDIO_CH`.
pub const PS3AV_STATUS_INVALID_AUDIO_CH: u32 = 0x08;
/// Reply status `UNSUPPORTED_VERSION`.
pub const PS3AV_STATUS_UNSUPPORTED_VERSION: u32 = 0x09;
/// Reply status `INVALID_SAMPLE_SIZE`.
pub const PS3AV_STATUS_INVALID_SAMPLE_SIZE: u32 = 0x0A;
/// Reply status `FAILURE`.
pub const PS3AV_STATUS_FAILURE: u32 = 0x0B;
/// Reply status `UNSUPPORTED_COMMAND`.
pub const PS3AV_STATUS_UNSUPPORTED_COMMAND: u32 = 0x0C;
/// Reply status `BUFFER_OVERFLOW`.
pub const PS3AV_STATUS_BUFFER_OVERFLOW: u32 = 0x0D;
/// Reply status `INVALID_VIDEO_PARAM`.
pub const PS3AV_STATUS_INVALID_VIDEO_PARAM: u32 = 0x0E;
/// Reply status `NO_SEL`.
pub const PS3AV_STATUS_NO_SEL: u32 = 0x0F;
/// Reply status `INVALID_AV_PARAM`.
pub const PS3AV_STATUS_INVALID_AV_PARAM: u32 = 0x10;
/// Reply status `INVALID_AUDIO_PARAM`.
pub const PS3AV_STATUS_INVALID_AUDIO_PARAM: u32 = 0x11;
/// Reply status `UNSUPPORTED_HDMI_MODE`.
pub const PS3AV_STATUS_UNSUPPORTED_HDMI_MODE: u32 = 0x12;
/// Reply status `NO_SYNC_HEAD`.
pub const PS3AV_STATUS_NO_SYNC_HEAD: u32 = 0x13;

// AV ports as the packets name them.
// - vsh maps each of the six to its own per-port slot and bounds the
//   port at SPDIF_1 [OFW-4.93 vsh/module/vsh.self a:0x5E2F38-0x5E2F60].
// - It puts AVMULTI_0 in ADD_SIGNAL_CTL
//   [OFW-4.93 vsh/module/vsh.self a:0x5E235C-0x5E2364].
// - It sends AUDIO_MUTE only for the two S/PDIF ports
//   [OFW-4.93 vsh/module/vsh.self a:0x5E5170-0x5E517C].

/// AV port `HDMI_0` as the packets name it.
pub const PS3AV_AVPORT_HDMI_0: u16 = 0x00;
/// AV port `HDMI_1` as the packets name it.
pub const PS3AV_AVPORT_HDMI_1: u16 = 0x01;
/// AV port `AVMULTI_0` as the packets name it.
pub const PS3AV_AVPORT_AVMULTI_0: u16 = 0x10;
/// AV port `AVMULTI_1` as the packets name it.
pub const PS3AV_AVPORT_AVMULTI_1: u16 = 0x11;
/// AV port `SPDIF_0` as the packets name it.
pub const PS3AV_AVPORT_SPDIF_0: u16 = 0x20;
/// AV port `SPDIF_1` as the packets name it.
pub const PS3AV_AVPORT_SPDIF_1: u16 = 0x21;

// Video heads. When vsh builds a VIDEO_MODE, it tests the head for 0 and 1
// [OFW-4.93 vsh/module/vsh.self a:0x5E7300-0x5E7324], but it sends the
// packet for a higher head too. For some modes it sends two packets
// [OFW-4.93 vsh/module/vsh.self a:0x5E74D4-0x5E74E8], the second with the
// other head [OFW-4.93 vsh/module/vsh.self a:0x5E7404-0x5E7428]. Which
// head is HDMI is inferred.

/// Video head `A_HDMI`.
pub const PS3AV_HEAD_A_HDMI: u32 = 0;
/// Video head `B_ANALOG`.
pub const PS3AV_HEAD_B_ANALOG: u32 = 1;

// Event-enable bits carried by AV_INIT / ENABLE_EVENT / DISABLE_EVENT.
// Unestablished: vsh copies the word from its own caller unread.
/// Enabled-event bit `UNPLUGGED`.
pub const PS3AV_EVENT_BIT_UNPLUGGED: u32 = 0x01;
/// Enabled-event bit `PLUGGED`.
pub const PS3AV_EVENT_BIT_PLUGGED: u32 = 0x02;
/// Enabled-event bit `HDCP_DONE`.
pub const PS3AV_EVENT_BIT_HDCP_DONE: u32 = 0x04;
/// Enabled-event bit `HDCP_FAIL`.
pub const PS3AV_EVENT_BIT_HDCP_FAIL: u32 = 0x08;
/// Enabled-event bit `HDCP_REAUTH`.
pub const PS3AV_EVENT_BIT_HDCP_REAUTH: u32 = 0x10;
/// Enabled-event bit `HDCP_TOPOLOGY`.
pub const PS3AV_EVENT_BIT_HDCP_TOPOLOGY: u32 = 0x20;
/// AV_INIT with this bit expects a 4-byte reply body.
pub const PS3AV_EVENT_BIT_UNK: u32 = 0x8000_0000;

// HDMI behaviour modes (AV_HDMI_MODE). The mode is one byte at +8
// followed by three zero bytes
// [OFW-4.93 vsh/module/vsh.self a:0x5E2248-0x5E2284]. The values are
// unestablished, since vsh copies the byte from its own caller.

/// HDMI behaviour mode `HDCP_OFF`.
pub const PS3AV_HDMI_BEHAVIOR_HDCP_OFF: u8 = 0x01;
/// HDMI behaviour mode `DVI`.
pub const PS3AV_HDMI_BEHAVIOR_DVI: u8 = 0x40;
/// HDMI behaviour mode `EDID_PASS`.
pub const PS3AV_HDMI_BEHAVIOR_EDID_PASS: u8 = 0x80;
/// HDMI behaviour mode `NORMAL`.
pub const PS3AV_HDMI_BEHAVIOR_NORMAL: u8 = 0xFF;

// Monitor descriptor vocabulary. Unestablished unless a line says
// otherwise: vsh copies the descriptor whole to its callers, and the
// code that reads these fields is not in the PS3AV routines.
/// Monitor type `NONE`.
pub const PS3AV_MONITOR_TYPE_NONE: u8 = 0;
/// Monitor type `HDMI`.
pub const PS3AV_MONITOR_TYPE_HDMI: u8 = 1;
/// Monitor type `DVI`.
pub const PS3AV_MONITOR_TYPE_DVI: u8 = 2;
/// Monitor type `AVMULTI`.
pub const PS3AV_MONITOR_TYPE_AVMULTI: u8 = 3;
/// Resolution bit `720X480P` in a monitor descriptor.
///
/// The AV manager sets one bit for each of the EDID video codes 2 and 3 in
/// the 60 Hz table [OFW-4.93 lv1 a:0x4470A4-0x4470D0]. The 50 Hz table has
/// [`PS3AV_RESBIT_720X576P`] at the same bits.
pub const PS3AV_RESBIT_720X480P: u32 = 0x0003;
/// Resolution bit `720X576P` in a monitor descriptor: the EDID video codes
/// 17 and 18 in the 50 Hz table [OFW-4.93 lv1 a:0x4470E8-0x447114].
pub const PS3AV_RESBIT_720X576P: u32 = 0x0003;
/// Resolution bit `1280X720P` in a monitor descriptor: the EDID video code 4
/// in the 60 Hz table [OFW-4.93 lv1 a:0x4470A4-0x4470D0].
pub const PS3AV_RESBIT_1280X720P: u32 = 0x0004;
/// Resolution bit `1920X1080I` in a monitor descriptor: the EDID video code 5
/// in the 60 Hz table [OFW-4.93 lv1 a:0x4470A4-0x4470D0].
pub const PS3AV_RESBIT_1920X1080I: u32 = 0x0008;
/// Resolution bit `1920X1080P` in a monitor descriptor: the EDID video code
/// 16 in the 60 Hz table [OFW-4.93 lv1 a:0x4470A4-0x4470D0].
pub const PS3AV_RESBIT_1920X1080P: u32 = 0x4000;
/// Colorimetry flag `XVYCC_601` in a monitor descriptor. vsh tests the
/// colorimetry byte under mask 0x3, the two xvYCC flags together
/// [OFW-4.93 vsh/module/vsh.self a:0x5DB4F8-0x5DB504].
pub const PS3AV_COLORIMETRY_XVYCC_601: u8 = 1;
/// Colorimetry flag `XVYCC_709` in a monitor descriptor; tested with
/// [`PS3AV_COLORIMETRY_XVYCC_601`].
pub const PS3AV_COLORIMETRY_XVYCC_709: u8 = 2;
/// Colorimetry flag `MD0` in a monitor descriptor.
pub const PS3AV_COLORIMETRY_MD0: u8 = 1 << 4;
/// Colorimetry flag `MD1` in a monitor descriptor.
pub const PS3AV_COLORIMETRY_MD1: u8 = 1 << 5;
/// Colorimetry flag `MD2` in a monitor descriptor.
pub const PS3AV_COLORIMETRY_MD2: u8 = 1 << 6;
/// Monitor descriptor flag `PS3AV_CS_SUPPORTED`. vsh tests this bit of
/// the RGB [OFW-4.93 vsh/module/vsh.self a:0x5DB4AC-0x5DB4B8] and YUV
/// 4:4:4 [OFW-4.93 vsh/module/vsh.self a:0x5DB4D4-0x5DB4DC] colour-space
/// bytes.
pub const PS3AV_CS_SUPPORTED: u8 = 1;
/// Monitor descriptor flag `PS3AV_RGB_SELECTABLE_QUANTIZATION_RANGE`.
/// vsh tests this bit of the RGB colour-space byte
/// [OFW-4.93 vsh/module/vsh.self a:0x5E2EF0-0x5E2EFC].
pub const PS3AV_RGB_SELECTABLE_QUANTIZATION_RANGE: u8 = 8;
/// Monitor descriptor flag `PS3AV_12BIT_COLOR`. vsh tests this bit of
/// the RGB [OFW-4.93 vsh/module/vsh.self a:0x5DB4C0] and YUV 4:4:4
/// [OFW-4.93 vsh/module/vsh.self a:0x5DB4E4] colour-space bytes.
pub const PS3AV_12BIT_COLOR: u8 = 16;
/// Monitor descriptor bound `AUDIO_BLK_MAX`.
pub const PS3AV_MON_INFO_AUDIO_BLK_MAX: usize = 16;
/// Audio block type `LPCM` in a monitor descriptor.
pub const PS3AV_MON_INFO_AUDIO_TYPE_LPCM: u8 = 1;
/// Audio block type `AC3` in a monitor descriptor.
pub const PS3AV_MON_INFO_AUDIO_TYPE_AC3: u8 = 2;
/// Audio block type `AAC` in a monitor descriptor.
pub const PS3AV_MON_INFO_AUDIO_TYPE_AAC: u8 = 6;
/// Audio block type `DTS` in a monitor descriptor.
pub const PS3AV_MON_INFO_AUDIO_TYPE_DTS: u8 = 7;
/// Audio block type `DDP` in a monitor descriptor.
pub const PS3AV_MON_INFO_AUDIO_TYPE_DDP: u8 = 10;
/// Audio block type `DTS_HD` in a monitor descriptor.
pub const PS3AV_MON_INFO_AUDIO_TYPE_DTS_HD: u8 = 11;
/// Audio block type `DOLBY_THD` in a monitor descriptor.
pub const PS3AV_MON_INFO_AUDIO_TYPE_DOLBY_THD: u8 = 12;
/// Bytes of the monitor descriptor in the reply for the AV multi output
/// [OFW-4.93 lv1 a:0x44802C].
pub const PS3AV_MONITOR_INFO_LEN: usize = 208;
/// Bytes of the monitor descriptor in the reply for an HDMI output
/// [OFW-4.93 lv1 a:0x44882C]. CellGov also sends them in the plugged event.
pub const PS3AV_MONITOR_INFO_HDMI_LEN: usize = 204;

/// Field offsets and modelled limits for the `ps3av_pkt_video_mode` packet.
///
/// The accepted ranges lack a direct AV manager observation.
/// The 32-bit stores do not establish the widths at `UNK2_OFFSET` and `ORDER_OFFSET`.
///
/// Facts: `lv2.uart.video_mode_layout`.
pub mod video_mode {
    /// `head` -- which output head the mode drives.
    pub const HEAD_OFFSET: usize = 8;
    /// `unk2`.
    pub const UNK2_OFFSET: usize = 14;
    /// `video_vid` -- the mode id, keying the SCE bounds table.
    pub const VID_OFFSET: usize = 16;
    /// `width`, in pixels.
    pub const WIDTH_OFFSET: usize = 20;
    /// `height`, in lines.
    pub const HEIGHT_OFFSET: usize = 24;
    /// `pitch`, in bytes.
    pub const PITCH_OFFSET: usize = 28;
    /// `video_out_format`.
    pub const OUT_FORMAT_OFFSET: usize = 32;
    /// `video_format`.
    pub const FORMAT_OFFSET: usize = 36;
    /// `video_order`.
    pub const ORDER_OFFSET: usize = 42;

    /// Highest accepted `video_format` and `video_out_format`.
    pub const FORMAT_MAX: u32 = 16;
    /// Set bit `n` for each `video_out_format` value `n` the AV
    /// manager accepts. The AV manager rejects a value inside
    /// [`FORMAT_MAX`] whose bit this mask clears.
    pub const OUT_FORMAT_ACCEPTED: u64 = 0x1CE07;
    /// Highest accepted `unk2`.
    pub const UNK2_MAX: u16 = 3;
    /// Highest accepted `video_order`.
    pub const ORDER_MAX: u16 = 1;
    /// The AV manager rejects a `pitch` or a `width` that is not
    /// aligned to this mask.
    pub const ALIGN_MASK: u32 = 7;
    /// The one `width` exempt from [`ALIGN_MASK`].
    pub const WIDTH_UNALIGNED_EXEMPT: u32 = 1280;
    /// `max_width` marking a bounds row that skips the width check.
    pub const WIDTH_UNCHECKED_MAX: u32 = 720;
    /// `height` accepted against a table row whose `max_height` is one
    /// of [`HEIGHT_TALL_MAX_HEIGHTS`], whatever that row bounds.
    pub const HEIGHT_TALL: u32 = 1470;
    /// The rows [`HEIGHT_TALL`] is accepted against.
    pub const HEIGHT_TALL_MAX_HEIGHTS: [u32; 3] = [721, 481, 577];
}

/// Descriptor layout in a `GET_MONITOR_INFO` reply or a plugged event.
///
/// The descriptor starts at byte 12 of the reply or byte 8 of the event.
/// vsh reads only `avport`, `cs_rgb`, `cs_yuv444`, `colorimetry`, `num_of_audio_block`
/// and the audio blocks. The other offsets are those at which the AV manager stores the fields of
/// the EDID:
/// - the identification, the type, the chromaticity, the gamma and the size
///   [OFW-4.93 lv1 a:0x4471A4-0x4471C4] [OFW-4.93 lv1 a:0x4482EC-0x4483E0];
/// - the name [OFW-4.93 lv1 a:0x448610-0x44862C];
/// - the resolution tables [OFW-4.93 lv1 a:0x447534-0x447560];
/// - `cs_yuv422` [OFW-4.93 lv1 a:0x447D28-0x447D38];
/// - `supported_ai`, the content types and the speakers [OFW-4.93 lv1 a:0x4475BC]
///   [OFW-4.93 lv1 a:0x44761C] [OFW-4.93 lv1 a:0x447960-0x447964];
/// - the stereoscopic timings [OFW-4.93 lv1 a:0x447680-0x44768C]
///   [OFW-4.93 lv1 a:0x447B34-0x447CA0].
///
/// Facts: `lv2.uart.monitor_descriptor_size`, `lv2.uart.monitor_audio_count`.
pub mod monitor_info {
    /// `avport` -- which port the descriptor answers for.
    pub const AVPORT_OFFSET: usize = 0;
    /// `monitor_id` -- the sink's EDID identification block.
    pub const MONITOR_ID_OFFSET: usize = 1;
    /// Bytes of `monitor_id`.
    pub const MONITOR_ID_LEN: usize = 10;
    /// `monitor_type` -- HDMI, DVI or AV-multi.
    pub const MONITOR_TYPE_OFFSET: usize = 11;
    /// `monitor_name`, NUL-padded.
    pub const MONITOR_NAME_OFFSET: usize = 12;
    /// Bytes of `monitor_name`.
    pub const MONITOR_NAME_LEN: usize = 16;

    /// First of the four resolution tables: `res_60`, `res_50`,
    /// `res_other`, `res_vesa`.
    pub const RES_TABLE_OFFSET: usize = 28;
    /// Tables at [`RES_TABLE_OFFSET`].
    pub const RES_TABLE_COUNT: usize = 4;
    /// Bytes per table: a `res_bits` word then a `native` word.
    pub const RES_TABLE_SIZE: usize = 8;
    /// Width of each of those two words.
    pub const RES_WORD_SIZE: usize = 4;

    /// `cs_rgb` -- colour-space support, RGB.
    pub const CS_RGB_OFFSET: usize = 60;
    /// `cs_yuv444`.
    pub const CS_YUV444_OFFSET: usize = 61;
    /// `cs_yuv422`.
    pub const CS_YUV422_OFFSET: usize = 62;
    /// `colorimetry` flags.
    pub const COLORIMETRY_OFFSET: usize = 63;

    /// First of the eight chromaticity words: red x/y, green x/y,
    /// blue x/y, white x/y, each a 10-bit CIE fraction in a `u16`.
    pub const COLOR_COORD_OFFSET: usize = 64;
    /// Words at [`COLOR_COORD_OFFSET`].
    pub const COLOR_COORD_COUNT: usize = 8;
    /// Width of one chromaticity word.
    pub const COLOR_COORD_SIZE: usize = 2;

    /// `gamma`: the gamma byte of the EDID plus 100
    /// [OFW-4.93 lv1 a:0x4483B8-0x4483C0].
    pub const GAMMA_OFFSET: usize = 80;
    /// `supported_ai`.
    pub const SUPPORTED_AI_OFFSET: usize = 84;
    /// `speaker_info`.
    pub const SPEAKER_INFO_OFFSET: usize = 85;
    /// `num_of_audio_block`.
    pub const NUM_AUDIO_BLOCK_OFFSET: usize = 86;

    /// First of the [`PS3AV_MON_INFO_AUDIO_BLK_MAX`] audio blocks,
    /// which end where `hor_screen_size` starts.
    ///
    /// [`PS3AV_MON_INFO_AUDIO_BLK_MAX`]: super::PS3AV_MON_INFO_AUDIO_BLK_MAX
    pub const AUDIO_BLOCK_OFFSET: usize = 88;
    /// Bytes per audio block: `type`, `max_ch`, `fs`, `sbit`.
    pub const AUDIO_BLOCK_SIZE: usize = 4;

    /// `hor_screen_size`, in centimetres.
    pub const HOR_SCREEN_SIZE_OFFSET: usize = 152;
    /// `ver_screen_size`, in centimetres.
    pub const VER_SCREEN_SIZE_OFFSET: usize = 154;
    /// `supported_content_types`.
    pub const CONTENT_TYPES_OFFSET: usize = 156;
    /// First of the five stereoscopic-timing blocks, eight bytes each.
    /// The blocks end at offset 200. What the bytes after them hold is
    /// unestablished.
    pub const RES_3D_OFFSET: usize = 160;

    // A wrong stride or count fails the build rather than shifting
    // the fields after it.
    const _: () = assert!(MONITOR_ID_OFFSET + MONITOR_ID_LEN == MONITOR_TYPE_OFFSET);
    const _: () = assert!(MONITOR_NAME_OFFSET + MONITOR_NAME_LEN == RES_TABLE_OFFSET);
    const _: () = assert!(RES_WORD_SIZE * 2 == RES_TABLE_SIZE);
    const _: () = assert!(RES_TABLE_OFFSET + RES_TABLE_COUNT * RES_TABLE_SIZE == CS_RGB_OFFSET);
    const _: () =
        assert!(COLOR_COORD_OFFSET + COLOR_COORD_COUNT * COLOR_COORD_SIZE == GAMMA_OFFSET);
    const _: () = assert!(
        AUDIO_BLOCK_OFFSET + super::PS3AV_MON_INFO_AUDIO_BLK_MAX * AUDIO_BLOCK_SIZE
            == HOR_SCREEN_SIZE_OFFSET
    );
    const _: () = assert!(RES_3D_OFFSET < super::PS3AV_MONITOR_INFO_LEN);
}

/// KSV of the HDMI transmitter, as GET_AKSV reports it. CellGov's own
/// value: a console's KSVs are private to it, and no reading here sees
/// one.
pub const PS3AV_AKSV_VALUE: [u8; 5] = [0x00, 0x00, 0x0F, 0xFF, 0xFF];
/// KSV of the single HDCP sink, as BKSV lists and HDCP events report it.
/// CellGov's own value, as [`PS3AV_AKSV_VALUE`].
pub const PS3AV_BKSV_VALUE: [u8; 5] = [0xFF, 0xFF, 0xF0, 0x00, 0x00];

// Audio-mode vocabulary (AUDIO_MODE packet). Unestablished: vsh copies
// the AUDIO_MODE body from its own caller.
/// Audio-mode value `FS_192K`.
pub const PS3AV_AUDIO_FS_192K: u32 = 7;
/// Audio-mode value `SOURCE_SERIAL`.
pub const PS3AV_AUDIO_SOURCE_SERIAL: u32 = 0;
/// Audio-mode value `SOURCE_SPDIF`.
pub const PS3AV_AUDIO_SOURCE_SPDIF: u32 = 1;
/// Audio-port bits for AUDIO_ACTIVE / AUDIO_INACTIVE / AUDIO_SPDIF_BIT.
/// Unestablished: vsh copies the port word from its own caller.
pub const PS3AV_AUDIO_PORT_HDMI_0: u32 = 1 << 0;
/// Audio-port bit `HDMI_1`.
pub const PS3AV_AUDIO_PORT_HDMI_1: u32 = 1 << 1;
/// Audio-port bit `AVMULTI`.
pub const PS3AV_AUDIO_PORT_AVMULTI: u32 = 1 << 10;
/// Audio-port bit `SPDIF_0`.
pub const PS3AV_AUDIO_PORT_SPDIF_0: u32 = 1 << 20;
/// Audio-port bit `SPDIF_1`.
pub const PS3AV_AUDIO_PORT_SPDIF_1: u32 = 1 << 21;

// Fixed packet sizes the parser checks a command against (header
// included); a command whose size is data-dependent or unchecked is
// absent here. Each is the size vsh queues for that command, except where
// a line says otherwise. A line's tag cites the call that queues it.
/// Size of the `AV_INIT` command packet, header included
/// [OFW-4.93 vsh/module/vsh.self a:0x5E01D0-0x5E01E0].
pub const PS3AV_PKT_AV_INIT_LEN: usize = 12;
/// Size of the `GET_MONITOR_INFO` command packet, header included
/// [OFW-4.93 vsh/module/vsh.self a:0x5E3630-0x5E363C].
pub const PS3AV_PKT_GET_MONITOR_INFO_LEN: usize = 12;
/// Size of the `GET_BKSV` command packet, header included
/// [OFW-4.93 vsh/module/vsh.self a:0x5E3C4C-0x5E3C58].
pub const PS3AV_PKT_GET_BKSV_LEN: usize = 12;
/// Size of the `ENABLE_EVENT` command packet, header included
/// [OFW-4.93 vsh/module/vsh.self a:0x5E036C-0x5E0378].
pub const PS3AV_PKT_ENABLE_EVENT_LEN: usize = 12;
/// Size of the `AV_AUDIO_MUTE` command packet, header included
/// [OFW-4.93 vsh/module/vsh.self a:0x5E0790-0x5E07C0].
pub const PS3AV_PKT_AV_AUDIO_MUTE_LEN: usize = 12;
/// Size of the `NULL_CMD` command packet, header included.
/// Unestablished: vsh never builds the command.
pub const PS3AV_PKT_NULL_CMD_LEN: usize = 12;
/// Size of the `VIDEO_DISABLE_SIG` command packet, header included
/// [OFW-4.93 vsh/module/vsh.self a:0x5E403C-0x5E4054].
pub const PS3AV_PKT_VIDEO_DISABLE_SIG_LEN: usize = 12;
/// Size of the `YTRAPCONTROL` command packet, header included
/// [OFW-4.93 vsh/module/vsh.self a:0x5E418C-0x5E4198].
pub const PS3AV_PKT_YTRAPCONTROL_LEN: usize = 12;
/// Size of the `ACP_CTRL` command packet, header included
/// [OFW-4.93 vsh/module/vsh.self a:0x5E056C-0x5E0580].
pub const PS3AV_PKT_ACP_CTRL_LEN: usize = 12;
/// Size of the `SET_ACP_PACKET` command packet, header included
/// [OFW-4.93 vsh/module/vsh.self a:0x5E068C-0x5E0694].
pub const PS3AV_PKT_SET_ACP_PACKET_LEN: usize = 44;
/// Size of the `ADD_SIGNAL_CTL` command packet, header included
/// [OFW-4.93 vsh/module/vsh.self a:0x5E2398-0x5E23A4].
pub const PS3AV_PKT_ADD_SIGNAL_CTL_LEN: usize = 12;
/// Size of the `SET_CGMS_WSS` command packet, header included
/// [OFW-4.93 vsh/module/vsh.self a:0x5E28C0-0x5E28D8].
pub const PS3AV_PKT_SET_CGMS_WSS_LEN: usize = 16;
/// Size of the `SET_HDMI_MODE` command packet, header included
/// [OFW-4.93 vsh/module/vsh.self a:0x5E2270-0x5E2288].
pub const PS3AV_PKT_SET_HDMI_MODE_LEN: usize = 12;
/// Size of the `VIDEO_FORMAT` command packet, header included
/// [OFW-4.93 vsh/module/vsh.self a:0x5E7AEC-0x5E7B70].
pub const PS3AV_PKT_VIDEO_FORMAT_LEN: usize = 20;
/// Size of the `VIDEO_ROUTE` command packet, header included
/// [OFW-4.93 vsh/module/vsh.self a:0x5E68B4-0x5E68BC].
pub const PS3AV_PKT_VIDEO_ROUTE_LEN: usize = 24;
/// Size of the `VIDEO_PITCH` command packet, header included
/// [OFW-4.93 vsh/module/vsh.self a:0x5E6084-0x5E6094].
pub const PS3AV_PKT_VIDEO_PITCH_LEN: usize = 16;
/// Size of the `AUDIO_MODE` command packet, header included
/// [OFW-4.93 vsh/module/vsh.self a:0x5E4FA4-0x5E4FC8].
pub const PS3AV_PKT_AUDIO_MODE_LEN: usize = 68;
/// Size of the `AUDIO_SET_ACTIVE` command packet, header included
/// [OFW-4.93 vsh/module/vsh.self a:0x5E52B0-0x5E52BC].
pub const PS3AV_PKT_AUDIO_SET_ACTIVE_LEN: usize = 12;
/// Size of the `AUDIO_SPDIF_BIT` command packet, header included
/// [OFW-4.93 vsh/module/vsh.self a:0x5E5A80-0x5E5A84].
pub const PS3AV_PKT_AUDIO_SPDIF_BIT_LEN: usize = 64;
/// Size of the `AUDIO_CTRL` command packet, header included
/// [OFW-4.93 vsh/module/vsh.self a:0x5E58FC-0x5E5900].
pub const PS3AV_PKT_AUDIO_CTRL_LEN: usize = 28;
/// Size of the `INC_AVSET` command packet, header included: the AVB_PARAM
/// head, ahead of its sub-packets. vsh's AVB_PARAM with every count zero
/// is this long [OFW-4.93 vsh/module/vsh.self a:0x5DA330-0x5DA348].
pub const PS3AV_PKT_INC_AVSET_LEN: usize = 16;
/// Size of the `VIDEO_MODE` command packet, header included
/// [OFW-4.93 vsh/module/vsh.self a:0x5E7424-0x5E7428].
pub const PS3AV_PKT_VIDEO_MODE_LEN: usize = 48;
/// Size of the `AV_VIDEO_CS` command packet, header included. vsh queues
/// cid 0x10001 at this size
/// [OFW-4.93 vsh/module/vsh.self a:0x5E1184-0x5E118C]; that the cid is
/// this command is inferred.
pub const PS3AV_PKT_AV_VIDEO_CS_LEN: usize = 24;
/// Size of the `AV_AUDIO_PARAM` command packet, header included. vsh
/// queues cid 0x20001 at this size
/// [OFW-4.93 vsh/module/vsh.self a:0x5E2098-0x5E20A0]; that the cid is
/// this command is inferred.
pub const PS3AV_PKT_AV_AUDIO_PARAM_LEN: usize = 32;

// Reply body sizes.
/// Length of the `AV_INIT` reply body. vsh requires exactly this length
/// before it reads the body
/// [OFW-4.93 vsh/module/vsh.self a:0x5E0100-0x5E0110].
pub const PS3AV_REPLY_AV_INIT_LEN: usize = 4;
/// Length of the `GET_HW_CONF` reply body. Unestablished: vsh checks no
/// length and reads three `u16` from the body's first six bytes.
pub const PS3AV_REPLY_GET_HW_CONF_LEN: usize = 8;
/// Length of the `GET_AKSV` reply body. Unestablished: vsh reads a size
/// word and copies the bytes after it, and never tests this length.
pub const PS3AV_REPLY_GET_AKSV_LEN: usize = 16;
/// Length of the `VIDEO_GET_HW_CONF` reply body. Unestablished: vsh
/// reads the body's last byte only.
pub const PS3AV_REPLY_VIDEO_GET_HW_CONF_LEN: usize = 4;
/// Length of the `GET_CEC_CONFIG` reply body. Unestablished: the command
/// is 4.93's, and its reply handler is not read.
pub const PS3AV_REPLY_GET_CEC_CONFIG_LEN: usize = 4;
/// `ps3av_pkt_get_bksv_reply` ahead of its KSV array. vsh reads the port
/// at body +0 and the count at +4, refuses more than 16, and takes the
/// 5-byte KSVs from +8 [OFW-4.93 vsh/module/vsh.self a:0x5E389C-0x5E390C].
pub const PS3AV_REPLY_GET_BKSV_HEAD_LEN: usize = 8;
/// `ps3av_pkt_hdmi_hdcp_done_event` ahead of its KSV array.
/// Unestablished: vsh does not parse HDCP events.
pub const PS3AV_EVENT_HDCP_DONE_HEAD_LEN: usize = 12;

/// `sys_uart_get_params` output: `rx_buf_size u64, tx_buf_size u64`.
pub const SYS_UART_PARAMS_LEN: usize = 16;
