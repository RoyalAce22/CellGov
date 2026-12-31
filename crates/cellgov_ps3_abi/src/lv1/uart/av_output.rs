//! The AV manager's commands that configure the video and audio outputs, and
//! the status of each reply.
//!
//! These commands change only registers of the video and audio hardware, and
//! values that later commands store to that hardware. No reply gives one of
//! them back.
//!
//! Facts: `topic:lv1.uart.av_manager`.

use crate::lv2::uart::{
    video_mode, PS3AV_AVPORT_AVMULTI_0, PS3AV_CID_AV_ADD_SIGNAL_CTL, PS3AV_CID_AV_SET_CGMS_WSS,
    PS3AV_CID_VIDEO_FORMAT, PS3AV_CID_VIDEO_ROUTE, PS3AV_HEAD_B_ANALOG, PS3AV_STATUS_INVALID_PORT,
    PS3AV_STATUS_INVALID_VIDEO_PARAM, PS3AV_STATUS_NO_SEL, PS3AV_STATUS_SUCCESS,
};

/// The offset of the head, a word, in a `VIDEO_FORMAT` command
/// [OFW-4.93 lv1 a:0x457888-0x457894].
pub const AV_VIDEO_FORMAT_HEAD_OFFSET: usize = 8;

/// The offset of the format, a word, in a `VIDEO_FORMAT` command
/// [OFW-4.93 lv1 a:0x4578B0].
pub const AV_VIDEO_FORMAT_FORMAT_OFFSET: usize = 12;

/// The offset of the order, a halfword, in a `VIDEO_FORMAT` command
/// [OFW-4.93 lv1 a:0x4578B4].
pub const AV_VIDEO_FORMAT_ORDER_OFFSET: usize = 18;

/// The offset of the mode, one byte, in an `AV_HDMI_MODE` command
/// [OFW-4.93 lv1 a:0x445FCC].
pub const AV_HDMI_MODE_OFFSET: usize = 8;

/// The offset of the video mode of the analog output, a halfword, in an
/// `AV_VIDEO_YTRAPCONTROL` command [OFW-4.93 lv1 a:0x444580].
pub const AV_YTRAP_VIDEO_MODE_OFFSET: usize = 8;

/// The video modes for which the AV manager sends an
/// `AV_VIDEO_YTRAPCONTROL` command to the HDMI controller
/// [OFW-4.93 lv1 a:0x444588-0x44459C].
///
/// It replies to the command for another video mode at once.
pub const AV_YTRAP_CONTROLLER_VIDEO_MODES: [u16; 2] = [0, 5];

/// The offset of the AV port, a halfword, in these commands:
/// - `AV_AUDIO_MUTE` [OFW-4.93 lv1 a:0x448C5C];
/// - `AV_ADD_SIGNAL_CTL` [OFW-4.93 lv1 a:0x445580];
/// - `AV_SET_CGMS_WSS` [OFW-4.93 lv1 a:0x446754].
pub const AV_SIGNAL_PORT_OFFSET: usize = 8;

/// The AV port of the `AV_AUDIO_MUTE`, `AV_ADD_SIGNAL_CTL` or
/// `AV_SET_CGMS_WSS` command `command`, or `None` when `command` ends before
/// it.
pub fn av_signal_port(command: &[u8]) -> Option<u16> {
    let port = command.get(AV_SIGNAL_PORT_OFFSET..)?.first_chunk()?;
    Some(u16::from_be_bytes(*port))
}

/// The status of the reply to the `VIDEO_FORMAT` command `command`
/// [OFW-4.93 lv1 a:0x43EA14-0x43EA7C].
///
/// The status is [`PS3AV_STATUS_INVALID_VIDEO_PARAM`] in these cases:
/// - the head is above 1 [OFW-4.93 lv1 a:0x457894-0x4578A4];
/// - the format is above 16 [OFW-4.93 lv1 a:0x45766C-0x457674];
/// - the order is above 1 [OFW-4.93 lv1 a:0x457660-0x457668];
/// - `command` ends before one of them.
///
/// lv1 also checks the output format of the head. Its first value passes the
/// check [OFW-4.93 lv1 a:0x457724-0x457744]
/// [OFW-4.93 lv1 a:0x4580BC-0x458114]. The command `AVB_PARAM` can change it
/// [OFW-4.93 lv1 a:0x43F7E4-0x43F840] [OFW-4.93 lv1 a:0x457FC0-0x458008], and
/// this function does not take that change into account. See
/// [`AvParam::OutputFormat`](super::AvParam::OutputFormat).
fn video_format_status(command: &[u8]) -> u32 {
    let word = |offset: usize| {
        let word = command.get(offset..)?.first_chunk()?;
        Some(u32::from_be_bytes(*word))
    };
    let order = command
        .get(AV_VIDEO_FORMAT_ORDER_OFFSET..)
        .and_then(|rest| rest.first_chunk())
        .map(|order| u16::from_be_bytes(*order));
    let valid = word(AV_VIDEO_FORMAT_HEAD_OFFSET).is_some_and(|head| head <= PS3AV_HEAD_B_ANALOG)
        && word(AV_VIDEO_FORMAT_FORMAT_OFFSET)
            .is_some_and(|format| format <= video_mode::FORMAT_MAX)
        && order.is_some_and(|order| order <= video_mode::ORDER_MAX);
    if valid {
        PS3AV_STATUS_SUCCESS
    } else {
        PS3AV_STATUS_INVALID_VIDEO_PARAM
    }
}

/// The status of the reply to the command `command` with the id `id`, which
/// has the length of its row in
/// [`GAME_OS_AV_COMMANDS`](super::GAME_OS_AV_COMMANDS).
///
/// - `VIDEO_ROUTE` gets [`PS3AV_STATUS_NO_SEL`], because lv1 routes the
///   video only for the partition `PS2_GX_LPAR`
///   [OFW-4.93 lv1 a:0x43D86C-0x43D8E8].
/// - `VIDEO_FORMAT` gets [`PS3AV_STATUS_INVALID_VIDEO_PARAM`] for a value
///   that lv1 does not accept.
/// - `AV_ADD_SIGNAL_CTL` and `AV_SET_CGMS_WSS` get
///   [`PS3AV_STATUS_INVALID_PORT`] for a port other than the first AV multi
///   output [OFW-4.93 lv1 a:0x445580-0x4455B4]
///   [OFW-4.93 lv1 a:0x446754-0x4467A0].
/// - Each other command gets [`PS3AV_STATUS_SUCCESS`]. For a command that
///   [`waits`](super::GameOsAvCommand::waits), that is the status when the
///   HDMI controller accepts the command.
pub fn av_command_status(id: u32, command: &[u8]) -> u32 {
    match id {
        PS3AV_CID_VIDEO_ROUTE => PS3AV_STATUS_NO_SEL,
        PS3AV_CID_VIDEO_FORMAT => video_format_status(command),
        PS3AV_CID_AV_ADD_SIGNAL_CTL | PS3AV_CID_AV_SET_CGMS_WSS
            if av_signal_port(command) != Some(PS3AV_AVPORT_AVMULTI_0) =>
        {
            PS3AV_STATUS_INVALID_PORT
        }
        _ => PS3AV_STATUS_SUCCESS,
    }
}

/// Whether the AV manager sends the `AV_VIDEO_YTRAPCONTROL` command
/// `command` to the HDMI controller.
pub fn av_ytrap_waits(command: &[u8]) -> bool {
    command
        .get(AV_YTRAP_VIDEO_MODE_OFFSET..)
        .and_then(|rest| rest.first_chunk())
        .is_some_and(|mode| AV_YTRAP_CONTROLLER_VIDEO_MODES.contains(&u16::from_be_bytes(*mode)))
}
