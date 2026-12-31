//! The AV manager's commands on port 0 of the GameOS partition's virtual
//! UART, and its replies.
//!
//! The AV manager is a part of the system manager, `sysmgr_ss.fself` of
//! lv1's process archive. The command ids are the `PS3AV_CID_*` values of
//! [`crate::lv2::uart`].
//!
//! Facts: `topic:lv1.uart.av_manager`.

use std::ops::Range;

use super::av_display::{av_multi_monitor_info, AvDisplay, AV_MONITOR_PORT_OFFSET};
use crate::lv2::uart::{
    PS3AV_AVPORT_AVMULTI_0, PS3AV_CID_AUDIO_ACTIVE, PS3AV_CID_AUDIO_CTRL, PS3AV_CID_AUDIO_INACTIVE,
    PS3AV_CID_AUDIO_INIT, PS3AV_CID_AUDIO_MUTE, PS3AV_CID_AVB_PARAM, PS3AV_CID_AV_ADD_SIGNAL_CTL,
    PS3AV_CID_AV_AUDIO_MUTE, PS3AV_CID_AV_ENABLE_EVENT, PS3AV_CID_AV_GET_BKSV_LIST,
    PS3AV_CID_AV_GET_CEC_CONFIG, PS3AV_CID_AV_GET_HW_CONF, PS3AV_CID_AV_GET_MONITOR_INFO,
    PS3AV_CID_AV_HDMI_MODE, PS3AV_CID_AV_INIT, PS3AV_CID_AV_SET_ACP_PACKET,
    PS3AV_CID_AV_SET_CGMS_WSS, PS3AV_CID_AV_VIDEO_YTRAPCONTROL, PS3AV_CID_VIDEO_FORMAT,
    PS3AV_CID_VIDEO_GET_HW_CONF, PS3AV_CID_VIDEO_INIT, PS3AV_CID_VIDEO_ROUTE, PS3AV_EVENT_BIT_UNK,
    PS3AV_HEADER_LEN, PS3AV_MONITOR_INFO_HDMI_LEN, PS3AV_MONITOR_INFO_LEN,
    PS3AV_PKT_ADD_SIGNAL_CTL_LEN, PS3AV_PKT_AUDIO_CTRL_LEN, PS3AV_PKT_AUDIO_SET_ACTIVE_LEN,
    PS3AV_PKT_AV_AUDIO_MUTE_LEN, PS3AV_PKT_GET_BKSV_LEN, PS3AV_PKT_GET_MONITOR_INFO_LEN,
    PS3AV_PKT_SET_ACP_PACKET_LEN, PS3AV_PKT_SET_CGMS_WSS_LEN, PS3AV_PKT_SET_HDMI_MODE_LEN,
    PS3AV_PKT_VIDEO_FORMAT_LEN, PS3AV_PKT_VIDEO_ROUTE_LEN, PS3AV_PKT_YTRAPCONTROL_LEN,
    PS3AV_REPLY_BIT, PS3AV_REPLY_GET_BKSV_HEAD_LEN, PS3AV_REPLY_HEADER_LEN, PS3AV_VERSION,
};

/// The bytes of a command's header: the version, the length and the
/// command id.
pub const AV_COMMAND_HEADER_BYTES: usize = PS3AV_HEADER_LEN;

/// The bytes of a reply before its body: a command header and the status
/// word [OFW-4.93 lv1 a:0x43A98C-0x43A9BC].
pub const AV_REPLY_HEADER_BYTES: usize = PS3AV_REPLY_HEADER_LEN;

/// The bit that the AV manager sets in the command id of a reply
/// [OFW-4.93 lv1 a:0x43A994].
pub const AV_REPLY_BIT: u32 = PS3AV_REPLY_BIT;

/// The most bytes that the AV manager takes from its port in one read
/// [OFW-4.93 lv1 a:0x439C2C-0x439C30].
///
/// After a read of more bytes, the AV manager drops the bytes and reads
/// again.
pub const AV_READ_MAX: usize = 2047;

/// The most commands of one read that can wait for the HDMI controller.
///
/// The AV manager counts these commands from 0 to 7. The eighth sets the
/// count back to 0, and the AV manager then acts as if no command waits
/// [OFW-4.93 lv1 a:0x43A9E0-0x43A9FC] [OFW-4.93 lv1 a:0x43A7F4-0x43A804].
pub const AV_WAITING_MAX: usize = 7;

/// The highest version of an HDMI controller with which the AV manager
/// replies to some `SET_ACP_PACKET` and `AV_AUDIO_MUTE` commands before the
/// controller answers [OFW-4.93 lv1 a:0x438994-0x4389BC]
/// [OFW-4.93 lv1 a:0x446280-0x4462FC] [OFW-4.93 lv1 a:0x448C8C-0x448CD0].
pub const AV_CONTROLLER_ACP_AT_ONCE_MAX: u8 = 6;

/// The offset of the AV port, one byte, in a `SET_ACP_PACKET` command
/// [OFW-4.93 lv1 a:0x446270].
pub const AV_ACP_PORT_OFFSET: usize = 8;

/// The status of the reply to a command whose version is not
/// [`PS3AV_VERSION`] [OFW-4.93 lv1 a:0x43A604-0x43A62C].
///
/// The AV manager drops each byte that it read after that command.
pub const AV_STATUS_VERSION: u32 = 3;

/// The status of the reply to a command whose length is not the length
/// that the command has [OFW-4.93 lv1 a:0x439954-0x43996C]
/// [OFW-4.93 lv1 a:0x43A780-0x43A79C].
pub const AV_STATUS_LENGTH: u32 = 10;

/// The part of a command id that a reply for a wrong version or a wrong
/// length holds [OFW-4.93 lv1 a:0x43A614-0x43A61C]
/// [OFW-4.93 lv1 a:0x43A780-0x43A788].
pub const AV_ERROR_COMMAND_MASK: u32 = 0xFFFF;

/// The header of a command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AvCommandHeader {
    /// The version, the halfword at +0.
    pub version: u16,
    /// The bytes of the command with its header: the halfword at +2, plus 4
    /// [OFW-4.93 lv1 a:0x43A5C4-0x43A5C8].
    pub bytes: usize,
    /// The command id, the word at +4.
    pub command: u32,
}

impl AvCommandHeader {
    /// The header at the start of `bytes`, or `None` when `bytes` ends
    /// before the end of a header.
    pub fn read(bytes: &[u8]) -> Option<Self> {
        let [v0, v1, l0, l1, c0, c1, c2, c3] =
            *bytes.first_chunk::<{ AV_COMMAND_HEADER_BYTES }>()?;
        Some(Self {
            version: u16::from_be_bytes([v0, v1]),
            bytes: usize::from(u16::from_be_bytes([l0, l1])) + 4,
            command: u32::from_be_bytes([c0, c1, c2, c3]),
        })
    }
}

/// The reply that the AV manager writes for `command` with `status` and
/// the bytes `body` [OFW-4.93 lv1 a:0x43A98C-0x43A9BC].
///
/// The length at +2 counts the bytes after it.
pub fn av_reply(command: u32, status: u32, body: &[u8]) -> Vec<u8> {
    let length = (AV_REPLY_HEADER_BYTES - 4 + body.len()) as u16;
    let mut reply = Vec::with_capacity(AV_REPLY_HEADER_BYTES + body.len());
    reply.extend_from_slice(&PS3AV_VERSION.to_be_bytes());
    reply.extend_from_slice(&length.to_be_bytes());
    reply.extend_from_slice(&(command | AV_REPLY_BIT).to_be_bytes());
    reply.extend_from_slice(&status.to_be_bytes());
    reply.extend_from_slice(body);
    reply
}

/// What the body of a reply with status 0 holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AvReplyBody {
    /// The reply has no body.
    Empty,
    /// The word of [`av_init_data`] when the event word at +8 of the
    /// command has the bit [`PS3AV_EVENT_BIT_UNK`], and no body otherwise
    /// [OFW-4.93 lv1 a:0x445DB4-0x445E24].
    InitData,
    /// The halfwords of [`AvHardware::connectors`].
    Connectors,
    /// The word of [`AvHardware::cec_config`].
    CecConfig,
    /// The description of the display on the AV port that the command names:
    /// [`av_multi_monitor_info`] for the first AV multi output, and
    /// [`AvDisplay::info`] for an HDMI output.
    MonitorInfo,
    /// The list of the HDCP key selection vectors of a display with no HDCP.
    /// It holds these values and no vector
    /// [OFW-4.93 lv1 a:0x447010-0x447048]:
    /// - the AV port that the command names, a halfword;
    /// - two bytes that the AV manager does not set;
    /// - the count of vectors, the word 0.
    EmptyBksvList,
    /// The word 0.
    Zero,
}

/// A command of the AV manager whose reply a source gives, at one
/// firmware.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GameOsAvCommand {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The command id.
    pub command: u32,
    /// The bytes of the command with its header, or `None` for these commands:
    /// - `AUDIO_MUTE`, whose length the AV manager does not check
    ///   [OFW-4.93 lv1 a:0x437C2C] [OFW-4.93 lv1 a:0x439964-0x43996C];
    /// - `AVB_PARAM`, whose length depends on its parts; see
    ///   [`av_param_bytes`](super::av_param_bytes).
    pub bytes: Option<usize>,
    /// The body of the reply.
    pub body: AvReplyBody,
    /// Whether the AV manager sends the command to the HDMI controller, and
    /// writes the reply after the controller answers.
    pub waits: bool,
}

/// Each command whose reply a source gives, by ascending command id.
///
/// [`av_command_status`](super::av_command_status) gives the status of each
/// reply.
///
/// Facts: `topic:lv1.uart.av_manager`.
pub const GAME_OS_AV_COMMANDS: &[GameOsAvCommand] = &[
    // [OFW-4.93 lv1 a:0x445CA4] [OFW-4.93 lv1 a:0x445D70-0x445E40]
    GameOsAvCommand {
        firmware: "4.93",
        command: PS3AV_CID_AV_INIT,
        bytes: Some(12),
        body: AvReplyBody::InitData,
        waits: false,
    },
    // [OFW-4.93 lv1 a:0x4459B0] [OFW-4.93 lv1 a:0x445A7C-0x445B38]
    GameOsAvCommand {
        firmware: "4.93",
        command: PS3AV_CID_AV_GET_HW_CONF,
        bytes: Some(8),
        body: AvReplyBody::Connectors,
        waits: false,
    },
    // [OFW-4.93 lv1 a:0x447F5C] [OFW-4.93 lv1 a:0x448864-0x4489D4]
    // Only the command for an HDMI output waits
    // [OFW-4.93 lv1 a:0x4488AC-0x448908].
    GameOsAvCommand {
        firmware: "4.93",
        command: PS3AV_CID_AV_GET_MONITOR_INFO,
        bytes: Some(PS3AV_PKT_GET_MONITOR_INFO_LEN),
        body: AvReplyBody::MonitorInfo,
        waits: true,
    },
    // [OFW-4.93 lv1 a:0x446E24] [OFW-4.93 lv1 a:0x446F88-0x44707C]
    GameOsAvCommand {
        firmware: "4.93",
        command: PS3AV_CID_AV_GET_BKSV_LIST,
        bytes: Some(PS3AV_PKT_GET_BKSV_LEN),
        body: AvReplyBody::EmptyBksvList,
        waits: true,
    },
    // [OFW-4.93 lv1 a:0x445B3C] [OFW-4.93 lv1 a:0x445C08-0x445CA0]
    GameOsAvCommand {
        firmware: "4.93",
        command: PS3AV_CID_AV_ENABLE_EVENT,
        bytes: Some(12),
        body: AvReplyBody::Empty,
        waits: false,
    },
    // [OFW-4.93 lv1 a:0x444374] [OFW-4.93 lv1 a:0x444580-0x4445B4]
    // The command waits for the HDMI controller for two video modes
    // [OFW-4.93 lv1 a:0x4445BC-0x4445E8].
    GameOsAvCommand {
        firmware: "4.93",
        command: PS3AV_CID_AV_VIDEO_YTRAPCONTROL,
        bytes: Some(PS3AV_PKT_YTRAPCONTROL_LEN),
        body: AvReplyBody::Empty,
        waits: false,
    },
    // [OFW-4.93 lv1 a:0x448A18] [OFW-4.93 lv1 a:0x448C2C-0x448E14]
    // With an HDMI controller of a version above
    // `AV_CONTROLLER_ACP_AT_ONCE_MAX`, the AV manager sends the command for
    // each AV port except the second AV multi output
    // [OFW-4.93 lv1 a:0x448C5C-0x448C74].
    GameOsAvCommand {
        firmware: "4.93",
        command: PS3AV_CID_AV_AUDIO_MUTE,
        bytes: Some(PS3AV_PKT_AV_AUDIO_MUTE_LEN),
        body: AvReplyBody::Empty,
        waits: true,
    },
    // [OFW-4.93 lv1 a:0x446040] [OFW-4.93 lv1 a:0x4461C4-0x44635C]
    // The command waits for each packet type only with an HDMI controller of a
    // version above `AV_CONTROLLER_ACP_AT_ONCE_MAX`
    // [OFW-4.93 lv1 a:0x446210-0x44627C].
    GameOsAvCommand {
        firmware: "4.93",
        command: PS3AV_CID_AV_SET_ACP_PACKET,
        bytes: Some(PS3AV_PKT_SET_ACP_PACKET_LEN),
        body: AvReplyBody::Empty,
        waits: true,
    },
    // [OFW-4.93 lv1 a:0x4453F4] [OFW-4.93 lv1 a:0x445540-0x445690]
    GameOsAvCommand {
        firmware: "4.93",
        command: PS3AV_CID_AV_ADD_SIGNAL_CTL,
        bytes: Some(PS3AV_PKT_ADD_SIGNAL_CTL_LEN),
        body: AvReplyBody::Empty,
        waits: false,
    },
    // [OFW-4.93 lv1 a:0x4465A4] [OFW-4.93 lv1 a:0x44670C-0x4467C0]
    GameOsAvCommand {
        firmware: "4.93",
        command: PS3AV_CID_AV_SET_CGMS_WSS,
        bytes: Some(PS3AV_PKT_SET_CGMS_WSS_LEN),
        body: AvReplyBody::Empty,
        waits: false,
    },
    // [OFW-4.93 lv1 a:0x445E44] [OFW-4.93 lv1 a:0x445FA8-0x44603C]
    GameOsAvCommand {
        firmware: "4.93",
        command: PS3AV_CID_AV_HDMI_MODE,
        bytes: Some(PS3AV_PKT_SET_HDMI_MODE_LEN),
        body: AvReplyBody::Empty,
        waits: true,
    },
    // [OFW-4.93 lv1 a:0x449A38] [OFW-4.93 lv1 a:0x449B04-0x449B88]
    GameOsAvCommand {
        firmware: "4.93",
        command: PS3AV_CID_AV_GET_CEC_CONFIG,
        bytes: Some(8),
        body: AvReplyBody::CecConfig,
        waits: false,
    },
    // [OFW-4.93 lv1 a:0x43AAFC] [OFW-4.93 lv1 a:0x43D248-0x43D2D0]
    GameOsAvCommand {
        firmware: "4.93",
        command: PS3AV_CID_VIDEO_INIT,
        bytes: Some(8),
        body: AvReplyBody::Empty,
        waits: false,
    },
    // [OFW-4.93 lv1 a:0x43AB10] [OFW-4.93 lv1 a:0x43D828-0x43D908]
    GameOsAvCommand {
        firmware: "4.93",
        command: PS3AV_CID_VIDEO_ROUTE,
        bytes: Some(PS3AV_PKT_VIDEO_ROUTE_LEN),
        body: AvReplyBody::Empty,
        waits: false,
    },
    // [OFW-4.93 lv1 a:0x43AB18] [OFW-4.93 lv1 a:0x43E9B0-0x43EAA8]
    GameOsAvCommand {
        firmware: "4.93",
        command: PS3AV_CID_VIDEO_FORMAT,
        bytes: Some(PS3AV_PKT_VIDEO_FORMAT_LEN),
        body: AvReplyBody::Empty,
        waits: false,
    },
    // [OFW-4.93 lv1 a:0x43AB28] [OFW-4.93 lv1 a:0x43F598-0x43F628]
    // The body is a flag that is 0 unless the partition's mode is 3
    // [OFW-4.93 lv1 a:0x43F5D4-0x43F60C]. The mode is 3 only for the name
    // `PS2_GX_LPAR` [OFW-4.93 lv1 a:0x4390F8-0x4392E0].
    GameOsAvCommand {
        firmware: "4.93",
        command: PS3AV_CID_VIDEO_GET_HW_CONF,
        bytes: Some(8),
        body: AvReplyBody::Zero,
        waits: false,
    },
    // [OFW-4.93 lv1 a:0x43AB48] [OFW-4.93 lv1 a:0x43DA24-0x43DAAC]
    GameOsAvCommand {
        firmware: "4.93",
        command: PS3AV_CID_AUDIO_INIT,
        bytes: Some(8),
        body: AvReplyBody::Empty,
        waits: false,
    },
    // [OFW-4.93 lv1 a:0x437C2C] [OFW-4.93 lv1 a:0x43E610-0x43E6C4]
    // The function that the command runs always gives 1
    // [OFW-4.93 lv1 a:0x436D28-0x436D44], so no reply has the status 17.
    GameOsAvCommand {
        firmware: "4.93",
        command: PS3AV_CID_AUDIO_MUTE,
        bytes: None,
        body: AvReplyBody::Empty,
        waits: false,
    },
    // [OFW-4.93 lv1 a:0x43AB58] [OFW-4.93 lv1 a:0x43E558-0x43E60C]
    // The function that the command runs always gives 1
    // [OFW-4.93 lv1 a:0x4374BC-0x4374D4], so no reply has the status 17.
    GameOsAvCommand {
        firmware: "4.93",
        command: PS3AV_CID_AUDIO_ACTIVE,
        bytes: Some(PS3AV_PKT_AUDIO_SET_ACTIVE_LEN),
        body: AvReplyBody::Empty,
        waits: false,
    },
    // [OFW-4.93 lv1 a:0x43AB60] [OFW-4.93 lv1 a:0x43E4A0-0x43E554]
    // The function that the command runs always gives 1
    // [OFW-4.93 lv1 a:0x437740-0x437774], so no reply has the status 17.
    GameOsAvCommand {
        firmware: "4.93",
        command: PS3AV_CID_AUDIO_INACTIVE,
        bytes: Some(PS3AV_PKT_AUDIO_SET_ACTIVE_LEN),
        body: AvReplyBody::Empty,
        waits: false,
    },
    // [OFW-4.93 lv1 a:0x43AB70] [OFW-4.93 lv1 a:0x43E330-0x43E3E4]
    // The function that the command runs gives 1 for each value of its words
    // [OFW-4.93 lv1 a:0x436B94-0x436BE4], so no reply has the status 17.
    GameOsAvCommand {
        firmware: "4.93",
        command: PS3AV_CID_AUDIO_CTRL,
        bytes: Some(PS3AV_PKT_AUDIO_CTRL_LEN),
        body: AvReplyBody::Empty,
        waits: false,
    },
    // [OFW-4.93 lv1 a:0x43EAAC] [OFW-4.93 lv1 a:0x43F62C-0x43FB4C]
    // [`av_param`](super::av_param) gives the commands that wait.
    GameOsAvCommand {
        firmware: "4.93",
        command: PS3AV_CID_AVB_PARAM,
        bytes: None,
        body: AvReplyBody::Empty,
        waits: true,
    },
];

/// The command `command` at the firmware version `firmware`, or `None` when
/// no source gives its reply.
pub fn game_os_av_command(firmware: &str, command: u32) -> Option<&'static GameOsAvCommand> {
    GAME_OS_AV_COMMANDS
        .iter()
        .find(|row| row.firmware == firmware && row.command == command)
}

/// The word in the reply to `AV_INIT` for the first value `hw_config` of
/// lv1's node `sys.hw.config` [OFW-4.93 lv1 a:0x450710-0x450734]
/// [OFW-4.93 lv1 a:0x445DE8-0x445E0C].
///
/// Facts: `topic:lv1.uart.av_manager`.
pub const fn av_init_data(hw_config: u64) -> u32 {
    if hw_config & 1 << 61 == 0 && hw_config & 1 << 8 != 0 {
        0
    } else {
        0xFF
    }
}

/// The AV hardware of a console, as the AV manager reads it from the
/// HDMI controller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AvHardware {
    /// The count of HDMI outputs [OFW-4.93 lv1 a:0x4388D8-0x4388E0].
    pub hdmi_outputs: u8,
    /// The count of AV multi outputs [OFW-4.93 lv1 a:0x4388E4-0x4388F0].
    pub av_multi_outputs: u8,
    /// The version of the HDMI controller
    /// [OFW-4.93 lv1 a:0x438994-0x438998].
    pub controller_version: u8,
    /// The display on the HDMI output.
    pub display: AvDisplay,
}

/// The highest version of an HDMI controller that has no CEC
/// [OFW-4.93 lv1 a:0x449B5C-0x449B6C].
pub const AV_CONTROLLER_NO_CEC_MAX: u8 = 7;

impl AvHardware {
    /// Whether the HDMI controller has CEC.
    const fn has_cec(&self) -> bool {
        self.controller_version > AV_CONTROLLER_NO_CEC_MAX
    }

    /// The four halfwords in the reply to `AV_GET_HW_CONF`
    /// [OFW-4.93 lv1 a:0x445AD4-0x445B1C]:
    /// - 1 for a console with an HDMI output;
    /// - 1 for a console with an AV multi output;
    /// - the count of S/PDIF outputs, which lv1 sets to 1 for each console
    ///   [OFW-4.93 lv1 a:0x4388E8];
    /// - 1 for an HDMI controller with CEC.
    pub const fn connectors(&self) -> [u16; 4] {
        [
            (self.hdmi_outputs != 0) as u16,
            (self.av_multi_outputs != 0) as u16,
            1,
            self.has_cec() as u16,
        ]
    }

    /// The word in the reply to `AV_GET_CEC_CONFIG`: 1 for an HDMI
    /// controller with CEC [OFW-4.93 lv1 a:0x449B54-0x449B6C].
    pub const fn cec_config(&self) -> u32 {
        self.has_cec() as u32
    }
}

/// The bytes of the reply body `body` to the command `command`, for a
/// console with `hardware` and the `sys.hw.config` value `hw_config`.
///
/// `command` holds each byte of the command.
pub fn av_reply_body(
    body: AvReplyBody,
    command: &[u8],
    hardware: &AvHardware,
    hw_config: u64,
) -> Vec<u8> {
    match body {
        AvReplyBody::Empty => Vec::new(),
        AvReplyBody::InitData => {
            let events = command
                .get(AV_COMMAND_HEADER_BYTES..)
                .and_then(|rest| rest.first_chunk())
                .map_or(0, |word| u32::from_be_bytes(*word));
            if events & PS3AV_EVENT_BIT_UNK == 0 {
                Vec::new()
            } else {
                av_init_data(hw_config).to_be_bytes().to_vec()
            }
        }
        AvReplyBody::Connectors => hardware
            .connectors()
            .into_iter()
            .flat_map(u16::to_be_bytes)
            .collect(),
        AvReplyBody::CecConfig => hardware.cec_config().to_be_bytes().to_vec(),
        AvReplyBody::MonitorInfo => {
            let port = av_monitor_port(command).unwrap_or_default();
            if port == PS3AV_AVPORT_AVMULTI_0 {
                av_multi_monitor_info(hardware.av_multi_outputs).to_vec()
            } else {
                hardware.display.info(port as u8).to_vec()
            }
        }
        AvReplyBody::EmptyBksvList => {
            let port = av_monitor_port(command).unwrap_or_default();
            let mut list = vec![0; PS3AV_REPLY_GET_BKSV_HEAD_LEN];
            list[..2].copy_from_slice(&port.to_be_bytes());
            list
        }
        AvReplyBody::Zero => vec![0; 4],
    }
}

/// The offsets of the bytes that the AV manager does not set in the reply
/// with the body `body` to the command `command`. [`av_reply_body`] gives 0
/// for them.
///
/// They are the last four bytes of the description of an AV multi output
/// [OFW-4.93 lv1 a:0x4471CC-0x4471E8] [OFW-4.93 lv1 a:0x44802C], and the two
/// bytes after the port in a list of vectors
/// [OFW-4.93 lv1 a:0x446D70-0x446E08] [OFW-4.93 lv1 a:0x446FC0-0x447048].
pub fn av_reply_unset(body: AvReplyBody, command: &[u8]) -> Range<usize> {
    let unset = match body {
        AvReplyBody::MonitorInfo if av_monitor_port(command) == Some(PS3AV_AVPORT_AVMULTI_0) => {
            PS3AV_MONITOR_INFO_HDMI_LEN..PS3AV_MONITOR_INFO_LEN
        }
        AvReplyBody::EmptyBksvList => 2..4,
        _ => 0..0,
    };
    AV_REPLY_HEADER_BYTES + unset.start..AV_REPLY_HEADER_BYTES + unset.end
}

/// The AV port of the `AV_GET_MONITOR_INFO` or `AV_GET_BKSV_LIST` command
/// `command`, or `None` when `command` ends before it
/// [OFW-4.93 lv1 a:0x4488AC] [OFW-4.93 lv1 a:0x446FCC].
pub fn av_monitor_port(command: &[u8]) -> Option<u16> {
    let port = command.get(AV_MONITOR_PORT_OFFSET..)?.first_chunk()?;
    Some(u16::from_be_bytes(*port))
}

/// Each command id that the 4.93 AV manager has a handler for, ascending
/// [OFW-4.93 lv1 a:0x43F1A0-0x43F594].
///
/// The AV manager writes no reply to another command id, and goes on with
/// the next command [OFW-4.93 lv1 a:0x43A84C-0x43A85C].
pub const AV_HANDLED_COMMANDS: &[u32] = &[
    0x1, 0x2, 0x3, 0x4, 0x5, 0x6, 0x7, 0x9, 0xA, 0xB, 0xC, 0xD, 0xE, 0x1_0002, 0x1_0003, 0x1_0004,
    0x1_0005, 0x1_0006, 0x2_0002, 0x2_0003, 0x2_0004, 0x3_0001, 0x3_0003, 0x3_0004, 0x3_0005,
    0x3_0006, 0x3_0007, 0x4_0001, 0xA_0001, 0xA_0002, 0xA_0003, 0xA_0004, 0xA_0005, 0xA_0006,
    0x100_0001, 0x100_0003, 0x100_0004, 0x100_0005, 0x100_0006, 0x100_0009, 0x100_000A, 0x100_000B,
    0x100_000C, 0x200_0001, 0x200_0002, 0x200_0003, 0x200_0004, 0x200_0005, 0x200_0006, 0x200_0007,
    0x400_0001,
];
