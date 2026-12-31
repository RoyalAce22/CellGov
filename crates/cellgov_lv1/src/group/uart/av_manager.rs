//! The answers to `write_virtual_uart` calls that write bytes to the AV
//! manager's port.
//!
//! No source gives the time that the AV manager takes for a write. CellGov
//! chose to put the replies in the port's receive buffer at the partition's
//! write, as it does for the other service ports. The answer of the HDMI
//! controller, for which some commands wait, takes no time.
//!
//! The table [`cellgov_ps3_abi::lv1::uart::GAME_OS_AV_COMMANDS`] gives the
//! reply to a command. Another command that the AV manager handles is a
//! refusal that names it.
//!
//! CellGov does not drive a display or a speaker. A command that only drives
//! the video or audio hardware gets its reply. CellGov models one register
//! that such a command changes, the mute control of the audio device, and the
//! answer stores its new value. A load of another one stops the run. The AV
//! manager also keeps some values of these commands for later stores to the
//! hardware. No reply depends on them, so CellGov does not keep them.
//!
//! `AUDIO_ACTIVE` starts the outputs that have a mode. No output has one,
//! because only `AUDIO_MODE` gives an output a mode and CellGov refuses that
//! command. So the answered commands start no output.
//!
//! The AV manager also writes events to the port. CellGov models none of
//! them. The display that CellGov declares is connected before the
//! partition starts, does not change and sends no CEC message. So CellGov
//! does not keep the events that the partition enables.
//!
//! Facts: `topic:lv1.uart.av_manager`.

use std::ops::Range;

use cellgov_effects::{Effect, WritePayload};
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory};
use cellgov_ps3_abi::hw::audio_output::AX_MCTRL;
use cellgov_ps3_abi::lv1::gpu::AUDIO_REGISTER_BASE;
use cellgov_ps3_abi::lv1::partition::LPAR_ID_PME;
use cellgov_ps3_abi::lv1::repository::{self, field, first_field, RepositoryKey};
use cellgov_ps3_abi::lv1::uart::{
    av_command_status, av_monitor_port, av_mute_after, av_param, av_param_bytes, av_reply,
    av_reply_body, av_reply_unset, av_signal_port, av_ytrap_waits, game_os_av_command,
    AvCommandHeader, AvDisplay, AvHardware, AvParam, GameOsVirtualUartPort, AV_ACP_PORT_OFFSET,
    AV_CONTROLLER_ACP_AT_ONCE_MAX, AV_CONTROLLER_NO_CEC_MAX, AV_ERROR_COMMAND_MASK,
    AV_HDMI_MODE_OFFSET, AV_MULTI_AUDIO_BLOCK, AV_MULTI_SPEAKERS, AV_READ_MAX, AV_STATUS_LENGTH,
    AV_STATUS_MONITOR_PORT, AV_STATUS_VERSION, AV_WAITING_MAX,
};
use cellgov_ps3_abi::lv2::uart::{
    PS3AV_AVPORT_AVMULTI_0, PS3AV_AVPORT_AVMULTI_1, PS3AV_AVPORT_HDMI_0, PS3AV_AVPORT_HDMI_1,
    PS3AV_CID_AUDIO_MODE, PS3AV_CID_AVB_PARAM, PS3AV_CID_AV_AUDIO_MUTE, PS3AV_CID_AV_GET_BKSV_LIST,
    PS3AV_CID_AV_GET_MONITOR_INFO, PS3AV_CID_AV_HDMI_MODE, PS3AV_CID_AV_SET_ACP_PACKET,
    PS3AV_CID_AV_VIDEO_YTRAPCONTROL, PS3AV_CID_POISON_REPLY, PS3AV_HDMI_BEHAVIOR_NORMAL,
    PS3AV_LENGTH_POISON, PS3AV_RESBIT_1280X720P, PS3AV_RESBIT_1920X1080I, PS3AV_RESBIT_1920X1080P,
    PS3AV_RESBIT_720X480P, PS3AV_STATUS_FAILURE, PS3AV_STATUS_INVALID_AV_PARAM,
    PS3AV_STATUS_INVALID_PORT, PS3AV_VERSION,
};

use super::av_reply_buffer::AvReplyBuffer;
use super::registration::UartChange;
use super::write::{refuse, reply_answer, SentRequest, WriteInput};
use crate::answer::HypercallDisposition;
use crate::request::HypercallRequest;

/// The AV hardware that CellGov declares: one HDMI output, one AV multi
/// output and an HDMI controller with CEC.
///
/// The console's HDMI controller gives these values to the AV manager. A
/// CECH-2000 console, the series of the reference console, has one connector
/// of each kind and has CEC.
///
/// No source gives the version of its controller. A controller with CEC has a
/// version above [`AV_CONTROLLER_NO_CEC_MAX`], and CellGov chose the lowest
/// one, 8. The AV manager does the same for each version above 7.
///
/// The declared display sends no CEC message.
///
/// CellGov also declares that the controller accepts these messages of the AV
/// manager, because it models no fault of the controller:
/// - each packet that `SET_ACP_PACKET` sends to the HDMI output;
/// - the normal mode of `AV_HDMI_MODE`;
/// - the mute of a declared output by `AV_AUDIO_MUTE`;
/// - the parts of `AVB_PARAM` for the declared outputs.
///
/// Facts: `hw.av.cech_2000_connectors`, `hw.av.cech_2000_cec`,
/// `lv1.uart.av_manager.version_compares`.
const DECLARED_HARDWARE: AvHardware = AvHardware {
    hdmi_outputs: 1,
    av_multi_outputs: 1,
    controller_version: AV_CONTROLLER_NO_CEC_MAX + 1,
    display: DECLARED_DISPLAY,
};

/// The display that CellGov declares on the HDMI output.
///
/// A console takes these values from the display that is connected, so no
/// code gives them. CellGov declares a generic display with no maker, no
/// product, no name and no size:
/// - It has each 60 Hz mode that has a `PS3AV_RESBIT_*` constant, so that no
///   such mode of the partition is missing. The highest one is its native
///   mode.
/// - Its primaries and its white are those of ITU-R BT.709, which HDTV uses,
///   in 1/1024. Its gamma is 2.2, the usual gamma of a display.
/// - It has no 50 Hz mode, no computer mode and no color space other than
///   RGB, because CellGov declares the smallest display with the modes above.
/// - It has the audio and the speakers that lv1 gives the AV multi output.
/// - It has no HDCP, because no answer here models an HDCP exchange. So the
///   HDMI controller has no key selection vector to report for it.
const DECLARED_DISPLAY: AvDisplay = AvDisplay {
    modes_60: PS3AV_RESBIT_720X480P
        | PS3AV_RESBIT_1280X720P
        | PS3AV_RESBIT_1920X1080I
        | PS3AV_RESBIT_1920X1080P,
    native_60: PS3AV_RESBIT_1920X1080P,
    chromaticity: [655, 338, 307, 614, 154, 61, 320, 337],
    gamma: 220,
    speakers: AV_MULTI_SPEAKERS,
    audio: AV_MULTI_AUDIO_BLOCK,
};

const _: () = assert!(
    DECLARED_HARDWARE.controller_version > AV_CONTROLLER_ACP_AT_ONCE_MAX,
    "with this controller version, some SET_ACP_PACKET and AV_AUDIO_MUTE commands do not wait"
);

const _: () = assert!(
    DECLARED_HARDWARE.hdmi_outputs == 1 && DECLARED_HARDWARE.av_multi_outputs == 1,
    "av_param and the refusals of AV_AUDIO_MUTE and AVB_PARAM take one HDMI output and one AV multi \
     output"
);

/// The refusal of a write whose last command has more bytes than the write
/// sends.
///
/// The AV manager runs such a command with the bytes that its buffer holds
/// from before [OFW-4.93 lv1 a:0x43A5BC-0x43A5DC].
const SPLIT_REFUSAL: &str =
    "a virtual UART write that ends inside a command on the AV manager's port, which the AV \
     manager runs with bytes that it read before";

/// The refusal of a write of more bytes than the AV manager takes in one
/// read.
const READ_REFUSAL: &str =
    "a virtual UART write of more bytes than one read of the AV manager takes";

/// The refusal of replies that do not fit in the port's receive buffer.
const RECEIVE_BUFFER_REFUSAL: &str =
    "AV manager replies that are more than the free bytes of the port's receive buffer";

/// The refusal of a command whose reply needs the value of `sys.hw.config`
/// at a firmware for which no source gives it.
const HW_CONFIG_REFUSAL: &str =
    "an AV manager command at a firmware whose sys.hw.config no source gives";

/// The refusal of a `SET_ACP_PACKET` for a port that is not the declared HDMI
/// output. No source gives the controller's answer.
const ACP_PORT_REFUSAL: &str =
    "the SET_ACP_PACKET command of the AV manager for a port other than HDMI output 0";

/// The refusal of an `AV_GET_MONITOR_INFO` for the second HDMI output, which
/// the declared console does not have. lv1 asks the HDMI controller for it,
/// and no source gives the controller's answer.
const MONITOR_PORT_REFUSAL: &str =
    "the AV_GET_MONITOR_INFO command of the AV manager for HDMI output 1";

/// The refusal of an `AV_GET_BKSV_LIST` for the second HDMI output, for the
/// reason of [`MONITOR_PORT_REFUSAL`].
const BKSV_PORT_REFUSAL: &str = "the AV_GET_BKSV_LIST command of the AV manager for HDMI output 1";

/// The refusal of an `AV_HDMI_MODE` with a mode other than
/// [`PS3AV_HDMI_BEHAVIOR_NORMAL`]. lv1 sends each mode to the HDMI
/// controller, and no source gives what the controller does with it.
const HDMI_MODE_REFUSAL: &str =
    "the AV_HDMI_MODE command of the AV manager with a mode other than 0xFF";

/// The refusal of an `AV_VIDEO_YTRAPCONTROL` that lv1 sends to the HDMI
/// controller. No source gives the controller's answer.
const YTRAP_REFUSAL: &str =
    "the AV_VIDEO_YTRAPCONTROL command of the AV manager for the video mode 0 or 5";

/// The refusal of an `AV_AUDIO_MUTE` that lv1 sends to the HDMI controller for
/// an output that the declared console does not have.
const MUTE_PORT_REFUSAL: &str =
    "the AV_AUDIO_MUTE command of the AV manager for a port other than HDMI output 0 and AV multi \
     output 0";

/// The refusal of an [`AvParam::NoAvPart`].
const PARAM_NO_AV_PART_REFUSAL: &str =
    "an AVB_PARAM command of the AV manager with no part for an AV output";

/// The refusal of an [`AvParam::ChangedBytes`].
const PARAM_CHANGED_BYTES_REFUSAL: &str =
    "an AVB_PARAM command of the AV manager with a video part of an old version and less than 48 \
     bytes";

/// The refusal of an [`AvParam::OutputFormat`].
const PARAM_FORMAT_REFUSAL: &str =
    "an AVB_PARAM command of the AV manager with an output format other than 0";

/// The refusal of an [`AvParam::OtherOutput`].
const PARAM_PORT_REFUSAL: &str =
    "an AVB_PARAM command of the AV manager for an output other than HDMI output 0 and AV multi \
     output 0";

/// The refusal of an [`AvParam::LaterMessages`].
const PARAM_LATER_MESSAGES_REFUSAL: &str =
    "an AVB_PARAM command of the AV manager for which it sends more messages to the HDMI controller \
     after the one with the AV parts";

/// The refusal of an `AVB_PARAM` after a command of the same write that waits
/// for the HDMI controller.
///
/// For a video part and for an AV part of an HDMI output, the AV manager
/// exchanges messages with the controller while it runs the command
/// [OFW-4.93 lv1 a:0x43F740-0x43F750] [OFW-4.93 lv1 a:0x43FFE4-0x440024]. It
/// drops each answer that comes before the one for its message
/// [OFW-4.93 lv1 a:0x4380C8-0x438164], and so the answer for the earlier
/// command. The status of that command then depends on another answer.
const PARAM_AFTER_WAITING_REFUSAL: &str =
    "an AVB_PARAM command of the AV manager after a command of the same write that waits for the \
     HDMI controller";

/// The refusal of a write with more commands that wait for the HDMI
/// controller than the AV manager counts.
const WAITING_REFUSAL: &str =
    "a virtual UART write of more than 7 commands for which the AV manager waits for the HDMI \
     controller";

/// Declares [`unanswered`] from the ids of the commands that the AV manager
/// handles and CellGov does not answer.
macro_rules! unanswered_commands {
    ($($command:literal)*) => {
        /// The refusal that names `command`, or `None` for a command that
        /// the AV manager does not handle or that CellGov answers.
        const fn unanswered(command: u32) -> Option<&'static str> {
            match command {
                $($command => Some(concat!(
                    "the reply of the AV manager to command ",
                    stringify!($command)
                )),)*
                _ => None,
            }
        }
    };
}

unanswered_commands! {
    0x00000002 0x00000007 0x00000009 0x0000000A 0x0000000B 0x0000000C
    0x0000000D 0x0000000E 0x00010002 0x00010003 0x00010005 0x00010006
    0x00020003 0x00030004 0x00030005 0x00030006 0x00030007
    0x000A0001 0x000A0003 0x000A0004 0x000A0005 0x000A0006
    0x01000005 0x01000009 0x0100000A 0x0100000B 0x0100000C 0x02000002 0x02000006
}

const _: () = assert!(
    unanswered(PS3AV_CID_AUDIO_MODE).is_some(),
    "an answered AUDIO_MODE gives an output a mode, and a later AUDIO_ACTIVE then starts that \
     output"
);

/// What the AV manager does for the commands of one write.
#[derive(Debug, PartialEq, Eq)]
struct Outcome {
    /// The replies, in the order in which the AV manager writes them.
    replies: Vec<u8>,
    /// The value of the audio device's mute control after the commands, or
    /// `None` for a storage with no audio registers.
    mute: Option<u32>,
}

/// When the AV manager writes the reply to a command that has the right
/// length.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ReplyTime {
    /// When it runs the command.
    AtOnce,
    /// After the HDMI controller answers.
    AfterController,
    /// When it runs the command, with this status and no body.
    Failed(u32),
}

/// The first value of the node `sys.hw.config` at `firmware`, which the
/// system manager reads when it starts [OFW-4.93 lv1 a:0x450FA0-0x450FF8].
fn hw_config(firmware: &str) -> Option<u64> {
    const KEY: RepositoryKey = RepositoryKey {
        lpar: LPAR_ID_PME,
        n1: first_field(b"sys", 0),
        n2: field(b"hw", 0),
        n3: field(b"config", 0),
        n4: 0,
    };
    repository::lookup(&KEY, firmware).map(|node| node.v1)
}

/// Runs each command in `bytes` at `firmware`.
///
/// The AV manager handles these commands before it looks at the table:
/// - A command with the length [`PS3AV_LENGTH_POISON`] gets the id
///   [`PS3AV_CID_POISON_REPLY`] and the status [`PS3AV_STATUS_FAILURE`] for
///   any version, and the AV manager drops the bytes after it.
/// - A command with another version than [`PS3AV_VERSION`] gets the status
///   [`AV_STATUS_VERSION`], and the AV manager drops the bytes after it.
/// - A command that the AV manager does not handle gets no reply.
/// - A command with another length than its row gets the status
///   [`AV_STATUS_LENGTH`].
///
/// The AV manager runs each command of the read before it reads an answer of
/// the HDMI controller [OFW-4.93 lv1 a:0x43A750-0x43A75C]
/// [OFW-4.93 lv1 a:0x43A7E4-0x43A804]. So the replies to the commands that
/// wait for the controller come after the other replies, in the order of
/// the commands [OFW-4.93 lv1 a:0x439870-0x43989C]
/// [OFW-4.93 lv1 a:0x43A374-0x43A420].
///
/// lv1 gives the status 11 to a write that it reads while a command of an
/// earlier write waits. No write in CellGov gets it, because the answer of
/// the controller takes no time.
///
/// `kept` is the reply buffer before the write. It gives the bytes that the
/// AV manager does not set in a reply; see [`av_reply_unset`]. `mute` is the
/// value of the audio device's mute control before the write.
///
/// # Errors
///
/// Returns the refusal text in these cases:
/// - `bytes` is more than one read of the AV manager takes;
/// - `bytes` ends inside a command, or before a byte that a command needs;
/// - no source gives the reply to a command;
/// - an `AV_AUDIO_MUTE` or an `AVB_PARAM` is for an output that the declared
///   console does not have;
/// - an `AVB_PARAM` has no part for an AV output, a short video part of an old
///   version, or an output format other than 0;
/// - the AV manager sends more messages for an `AVB_PARAM` after the one with
///   the AV parts;
/// - an `AVB_PARAM` comes after a command that waits for the HDMI controller;
/// - a `SET_ACP_PACKET` is for another port than the declared HDMI output;
/// - an `AV_GET_MONITOR_INFO` or an `AV_GET_BKSV_LIST` is for the second HDMI
///   output;
/// - an `AV_HDMI_MODE` has a mode other than the normal one;
/// - an `AV_VIDEO_YTRAPCONTROL` waits for the HDMI controller;
/// - more than [`AV_WAITING_MAX`] commands wait for the HDMI controller;
/// - no source gives `sys.hw.config` at `firmware`.
///
/// Facts: `lv1.uart.av_manager.read_while_waiting`.
fn run(
    firmware: &str,
    bytes: &[u8],
    kept: &AvReplyBuffer,
    mute: Option<u32>,
) -> Result<Outcome, &'static str> {
    if bytes.len() > AV_READ_MAX {
        return Err(READ_REFUSAL);
    }
    let config = hw_config(firmware).ok_or(HW_CONFIG_REFUSAL)?;
    let mut outcome = Outcome {
        replies: Vec::new(),
        mute,
    };
    let mut after_controller = Vec::new();
    let mut rest = bytes;
    while !rest.is_empty() {
        let header = AvCommandHeader::read(rest).ok_or(SPLIT_REFUSAL)?;
        let id = header.command;
        // The count of the bytes left is a halfword, so this length takes no
        // byte from it [OFW-4.93 lv1 a:0x43A5BC-0x43A5F0].
        if header.bytes == usize::from(PS3AV_LENGTH_POISON) + 4 {
            let reply = av_reply(PS3AV_CID_POISON_REPLY, PS3AV_STATUS_FAILURE, &[]);
            outcome.replies.extend(reply);
            break;
        }
        if header.version != PS3AV_VERSION {
            let reply = av_reply(id & AV_ERROR_COMMAND_MASK, AV_STATUS_VERSION, &[]);
            outcome.replies.extend(reply);
            break;
        }
        let read = rest;
        let (command, after) = read.split_at_checked(header.bytes).ok_or(SPLIT_REFUSAL)?;
        rest = after;
        let Some(row) = game_os_av_command(firmware, id) else {
            match unanswered(id) {
                Some(refusal) => return Err(refusal),
                None => continue,
            }
        };
        let checked = match id {
            PS3AV_CID_AVB_PARAM => Some(av_param_bytes(read).ok_or(SPLIT_REFUSAL)?),
            _ => row.bytes,
        };
        // lv1 does not check against a length of 0
        // [OFW-4.93 lv1 a:0x439954-0x43996C].
        if checked.is_some_and(|bytes| bytes != 0 && bytes != header.bytes) {
            let reply = av_reply(id & AV_ERROR_COMMAND_MASK, AV_STATUS_LENGTH, &[]);
            outcome.replies.extend(reply);
            continue;
        }
        check_controller_command(id, command)?;
        if id == PS3AV_CID_AVB_PARAM && !after_controller.is_empty() {
            return Err(PARAM_AFTER_WAITING_REFUSAL);
        }
        let time = reply_time(id, read, row.waits)?;
        if let ReplyTime::Failed(status) = time {
            outcome.replies.extend(av_reply(id, status, &[]));
            continue;
        }
        let mute = outcome.mute.unwrap_or_default();
        let mute = av_mute_after(id, read, mute).ok_or(SPLIT_REFUSAL)?;
        outcome.mute = outcome.mute.map(|_| mute);
        let body = av_reply_body(row.body, command, &DECLARED_HARDWARE, config);
        let reply = av_reply(id, av_command_status(id, command), &body);
        let unset = av_reply_unset(row.body, command);
        if time == ReplyTime::AfterController {
            after_controller.push((reply, unset));
        } else {
            put_reply(&mut outcome.replies, reply, unset, kept);
        }
    }
    if after_controller.len() > AV_WAITING_MAX {
        return Err(WAITING_REFUSAL);
    }
    for (reply, unset) in after_controller {
        put_reply(&mut outcome.replies, reply, unset, kept);
    }
    Ok(outcome)
}

/// Refuses a command whose bytes ask the HDMI controller for something that
/// no source gives an answer for.
fn check_controller_command(id: u32, command: &[u8]) -> Result<(), &'static str> {
    let port = command.get(AV_ACP_PORT_OFFSET).copied().map(u16::from);
    if id == PS3AV_CID_AV_SET_ACP_PACKET && port != Some(PS3AV_AVPORT_HDMI_0) {
        return Err(ACP_PORT_REFUSAL);
    }
    let mode = command.get(AV_HDMI_MODE_OFFSET).copied();
    if id == PS3AV_CID_AV_HDMI_MODE && mode != Some(PS3AV_HDMI_BEHAVIOR_NORMAL) {
        return Err(HDMI_MODE_REFUSAL);
    }
    if id == PS3AV_CID_AV_VIDEO_YTRAPCONTROL && av_ytrap_waits(command) {
        return Err(YTRAP_REFUSAL);
    }
    Ok(())
}

/// When the AV manager replies to the command with the id `id` at the start of
/// `read`, where `row_waits` is what its table row gives.
fn reply_time(id: u32, read: &[u8], row_waits: bool) -> Result<ReplyTime, &'static str> {
    use ReplyTime::{AfterController, AtOnce, Failed};
    match id {
        // [OFW-4.93 lv1 a:0x4488AC-0x448908]
        PS3AV_CID_AV_GET_MONITOR_INFO => match av_monitor_port(read) {
            Some(PS3AV_AVPORT_HDMI_0) => Ok(AfterController),
            Some(PS3AV_AVPORT_HDMI_1) => Err(MONITOR_PORT_REFUSAL),
            Some(PS3AV_AVPORT_AVMULTI_0) => Ok(AtOnce),
            _ => Ok(Failed(AV_STATUS_MONITOR_PORT)),
        },
        // [OFW-4.93 lv1 a:0x446FCC-0x447000]
        PS3AV_CID_AV_GET_BKSV_LIST => match av_monitor_port(read) {
            Some(PS3AV_AVPORT_HDMI_0) => Ok(AfterController),
            Some(PS3AV_AVPORT_HDMI_1) => Err(BKSV_PORT_REFUSAL),
            _ => Ok(Failed(AV_STATUS_MONITOR_PORT)),
        },
        // [OFW-4.93 lv1 a:0x448C5C-0x448C74] [OFW-4.93 lv1 a:0x448D40-0x448D68]
        PS3AV_CID_AV_AUDIO_MUTE => match av_signal_port(read) {
            Some(PS3AV_AVPORT_HDMI_0 | PS3AV_AVPORT_AVMULTI_0) => Ok(AfterController),
            Some(PS3AV_AVPORT_AVMULTI_1) => Ok(Failed(PS3AV_STATUS_INVALID_PORT)),
            _ => Err(MUTE_PORT_REFUSAL),
        },
        PS3AV_CID_AVB_PARAM => match av_param(read) {
            AvParam::Sent => Ok(AfterController),
            AvParam::InvalidAvPart => Ok(Failed(PS3AV_STATUS_INVALID_AV_PARAM)),
            AvParam::Split => Err(SPLIT_REFUSAL),
            AvParam::NoAvPart => Err(PARAM_NO_AV_PART_REFUSAL),
            AvParam::ChangedBytes => Err(PARAM_CHANGED_BYTES_REFUSAL),
            AvParam::OutputFormat => Err(PARAM_FORMAT_REFUSAL),
            AvParam::OtherOutput => Err(PARAM_PORT_REFUSAL),
            AvParam::LaterMessages => Err(PARAM_LATER_MESSAGES_REFUSAL),
        },
        _ if row_waits => Ok(AfterController),
        _ => Ok(AtOnce),
    }
}

/// Appends `reply` to `replies`. The bytes at `unset` of the reply get the
/// values that `kept` holds at their place in the reply buffer.
fn put_reply(replies: &mut Vec<u8>, mut reply: Vec<u8>, unset: Range<usize>, kept: &AvReplyBuffer) {
    for offset in unset {
        if let Some(byte) = reply.get_mut(offset) {
            *byte = kept.byte(replies.len() + offset);
        }
    }
    replies.extend(reply);
}

/// The real address of the audio device's mute control.
const MUTE_CONTROL: u64 = AUDIO_REGISTER_BASE + AX_MCTRL;

/// The value of the audio device's mute control in `storage`, or `None` when
/// `storage` has no audio registers.
fn mute_control(storage: &GuestMemory) -> Option<u32> {
    storage.register_word(MUTE_CONTROL).map(|word| word.value)
}

/// The store of `mute` to the audio device's mute control, or `None` when
/// `mute` is `None`.
fn mute_store(request: &HypercallRequest, mute: Option<u32>) -> Option<Effect> {
    let bytes = mute?.to_be_bytes().to_vec();
    Some(Effect::SharedWriteIntent {
        range: ByteRange::new(GuestAddr::new(MUTE_CONTROL), bytes.len() as u64)?,
        bytes: WritePayload::new(bytes),
        source: request.unit,
        source_time: request.tick,
    })
}

/// The answer to a write of `sent` to the AV manager's port `row`.
///
/// [`reply_answer`] gives the answer for the replies. The answer also puts the
/// replies at the start of the AV manager's reply buffer, and stores the mute
/// control of the audio device when a command changed it.
///
/// No answer leaves a command that is not complete, so `sent` has no
/// earlier bytes.
///
/// The call is a refusal in these cases, in this order:
/// - [`run`] refuses a command;
/// - [`reply_answer`] refuses.
pub(super) fn write(
    request: &HypercallRequest,
    input: &WriteInput<'_>,
    firmware: &str,
    row: &GameOsVirtualUartPort,
    sent: &SentRequest,
) -> HypercallDisposition {
    let mute = mute_control(input.storage);
    let outcome = match run(firmware, &sent.bytes, input.uart.av_reply_buffer(), mute) {
        Ok(outcome) => outcome,
        Err(refusal) => return refuse(request, refusal),
    };
    let mut disposition = reply_answer(
        request,
        input,
        firmware,
        row,
        sent.bytes.len() as u64,
        &outcome.replies,
        RECEIVE_BUFFER_REFUSAL,
    );
    if let HypercallDisposition::Answered(answer) = &mut disposition {
        if outcome.mute != mute {
            answer.effects.extend(mute_store(request, outcome.mute));
        }
        if !outcome.replies.is_empty() {
            answer.push_change(UartChange::AvRepliesWritten(outcome.replies));
        }
    }
    disposition
}

#[cfg(test)]
#[path = "tests/av_manager_tests.rs"]
mod tests;
