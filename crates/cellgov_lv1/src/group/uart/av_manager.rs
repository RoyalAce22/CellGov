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
//! the video or audio hardware gets its reply and has no other effect.
//! CellGov does not model the hardware registers that such a command changes,
//! so a load of one stops the run. The AV manager also keeps some values of
//! these commands for later stores to the hardware. No reply depends on them,
//! so CellGov does not keep them.
//!
//! The AV manager also writes events to the port. CellGov models none of
//! them. The display that CellGov declares is connected before the
//! partition starts and does not change. So CellGov does not keep the events
//! that the partition enables.
//!
//! Facts: `topic:lv1.uart.av_manager`.

use std::ops::Range;

use cellgov_ps3_abi::lv1::partition::LPAR_ID_PME;
use cellgov_ps3_abi::lv1::repository::{self, field, first_field, RepositoryKey};
use cellgov_ps3_abi::lv1::uart::{
    av_command_status, av_monitor_port, av_reply, av_reply_body, av_reply_unset, av_ytrap_waits,
    game_os_av_command, AvCommandHeader, AvDisplay, AvHardware, GameOsVirtualUartPort,
    AV_ACP_PORT_OFFSET, AV_CONTROLLER_ACP_AT_ONCE_MAX, AV_CONTROLLER_NO_CEC_MAX,
    AV_ERROR_COMMAND_MASK, AV_HDMI_MODE_OFFSET, AV_MULTI_AUDIO_BLOCK, AV_MULTI_SPEAKERS,
    AV_READ_MAX, AV_STATUS_LENGTH, AV_STATUS_MONITOR_PORT, AV_STATUS_VERSION, AV_WAITING_MAX,
};
use cellgov_ps3_abi::lv2::uart::{
    PS3AV_AVPORT_AVMULTI_0, PS3AV_AVPORT_HDMI_0, PS3AV_AVPORT_HDMI_1, PS3AV_CID_AUDIO_INIT,
    PS3AV_CID_AVB_PARAM, PS3AV_CID_AV_GET_BKSV_LIST, PS3AV_CID_AV_GET_MONITOR_INFO,
    PS3AV_CID_AV_HDMI_MODE, PS3AV_CID_AV_SET_ACP_PACKET, PS3AV_CID_AV_VIDEO_YTRAPCONTROL,
    PS3AV_CID_POISON_REPLY, PS3AV_HDMI_BEHAVIOR_NORMAL, PS3AV_LENGTH_POISON,
    PS3AV_RESBIT_1280X720P, PS3AV_RESBIT_1920X1080I, PS3AV_RESBIT_1920X1080P,
    PS3AV_RESBIT_720X480P, PS3AV_STATUS_FAILURE, PS3AV_VERSION,
};

use super::av_reply_buffer::AvReplyBuffer;
use super::registration::UartChange;
use super::write::{refuse, reply_answer, SentRequest, WriteInput};
use crate::answer::HypercallDisposition;
use crate::group::gpu::audio_init_changes_nothing;
use crate::request::HypercallRequest;

/// The AV hardware that CellGov declares: one HDMI output, one AV multi
/// output and an HDMI controller with no CEC.
///
/// The console's HDMI controller gives these values to the AV manager, and
/// no source gives its answer. The version is the highest one with no CEC,
/// because CellGov models no CEC device.
///
/// CellGov also declares that the controller accepts each packet that
/// `SET_ACP_PACKET` sends to the HDMI output and the normal mode of
/// `AV_HDMI_MODE`, because it models no fault of the controller.
const DECLARED_HARDWARE: AvHardware = AvHardware {
    hdmi_outputs: 1,
    av_multi_outputs: 1,
    controller_version: AV_CONTROLLER_NO_CEC_MAX,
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
    "with this controller version, the reply to a SET_ACP_PACKET depends on the packet type"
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

/// The refusal of an `AUDIO_INIT` that changes a register. A hypercall
/// answer cannot store to a register file.
const AUDIO_INIT_REFUSAL: &str =
    "the AUDIO_INIT command of the AV manager after a store that changed the mute control of the \
     audio device";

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
    0x0000000D 0x0000000E 0x00010002 0x00010003 0x00010005 0x00010006 0x00020002
    0x00020003 0x00030001 0x00030003 0x00030004 0x00030005 0x00030006 0x00030007
    0x000A0001 0x000A0003 0x000A0004 0x000A0005 0x000A0006
    0x01000005 0x01000009 0x0100000A 0x0100000B 0x0100000C 0x02000002 0x02000003 0x02000004
    0x02000005 0x02000006 0x04000001
}

const _: () = assert!(
    unanswered(PS3AV_CID_AVB_PARAM).is_some(),
    "an answered AVB_PARAM sets the output format of a head, on which the status of a later \
     VIDEO_FORMAT also depends"
);

/// What the AV manager does for the commands of one write.
#[derive(Debug, Default, PartialEq, Eq)]
struct Outcome {
    /// The replies, in the order in which the AV manager writes them.
    replies: Vec<u8>,
    /// Whether a command sets the audio registers to their first values.
    inits_audio: bool,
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
/// AV manager does not set in a reply; see [`av_reply_unset`].
///
/// # Errors
///
/// Returns the refusal text in these cases:
/// - `bytes` is more than one read of the AV manager takes;
/// - `bytes` ends inside a command;
/// - no source gives the reply to a command;
/// - a `SET_ACP_PACKET` is for another port than the declared HDMI output;
/// - an `AV_GET_MONITOR_INFO` or an `AV_GET_BKSV_LIST` is for the second HDMI
///   output;
/// - an `AV_HDMI_MODE` has a mode other than the normal one;
/// - an `AV_VIDEO_YTRAPCONTROL` waits for the HDMI controller;
/// - more than [`AV_WAITING_MAX`] commands wait for the HDMI controller;
/// - no source gives `sys.hw.config` at `firmware`.
///
/// Facts: `lv1.uart.av_manager.read_while_waiting`.
fn run(firmware: &str, bytes: &[u8], kept: &AvReplyBuffer) -> Result<Outcome, &'static str> {
    if bytes.len() > AV_READ_MAX {
        return Err(READ_REFUSAL);
    }
    let config = hw_config(firmware).ok_or(HW_CONFIG_REFUSAL)?;
    let mut outcome = Outcome::default();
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
        let (command, after) = rest.split_at_checked(header.bytes).ok_or(SPLIT_REFUSAL)?;
        rest = after;
        let Some(row) = game_os_av_command(firmware, id) else {
            match unanswered(id) {
                Some(refusal) => return Err(refusal),
                None => continue,
            }
        };
        if header.bytes != row.bytes {
            let reply = av_reply(id & AV_ERROR_COMMAND_MASK, AV_STATUS_LENGTH, &[]);
            outcome.replies.extend(reply);
            continue;
        }
        check_controller_command(id, command)?;
        let Some(waits) = reply_waits(id, command, row.waits)? else {
            let reply = av_reply(id, AV_STATUS_MONITOR_PORT, &[]);
            outcome.replies.extend(reply);
            continue;
        };
        outcome.inits_audio |= id == PS3AV_CID_AUDIO_INIT;
        let body = av_reply_body(row.body, command, &DECLARED_HARDWARE, config);
        let reply = av_reply(id, av_command_status(id, command), &body);
        let unset = av_reply_unset(row.body, command);
        if waits {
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

/// Whether the reply to `command` waits for the HDMI controller, where
/// `row_waits` is what its table row gives. `None` is for a command that
/// names a port with no monitor, which gets [`AV_STATUS_MONITOR_PORT`].
fn reply_waits(id: u32, command: &[u8], row_waits: bool) -> Result<Option<bool>, &'static str> {
    match id {
        // [OFW-4.93 lv1 a:0x4488AC-0x448908]
        PS3AV_CID_AV_GET_MONITOR_INFO => match av_monitor_port(command) {
            Some(PS3AV_AVPORT_HDMI_0) => Ok(Some(row_waits)),
            Some(PS3AV_AVPORT_HDMI_1) => Err(MONITOR_PORT_REFUSAL),
            Some(PS3AV_AVPORT_AVMULTI_0) => Ok(Some(false)),
            _ => Ok(None),
        },
        // [OFW-4.93 lv1 a:0x446FCC-0x447000]
        PS3AV_CID_AV_GET_BKSV_LIST => match av_monitor_port(command) {
            Some(PS3AV_AVPORT_HDMI_0) => Ok(Some(row_waits)),
            Some(PS3AV_AVPORT_HDMI_1) => Err(BKSV_PORT_REFUSAL),
            _ => Ok(None),
        },
        _ => Ok(Some(row_waits)),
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

/// The answer to a write of `sent` to the AV manager's port `row`.
///
/// [`reply_answer`] gives the answer for the replies. The answer also puts the
/// replies at the start of the AV manager's reply buffer.
///
/// No answer leaves a command that is not complete, so `sent` has no
/// earlier bytes.
///
/// The call is a refusal in these cases, in this order:
/// - [`run`] refuses a command;
/// - a command is `AUDIO_INIT`, and it changes a register; see
///   [`audio_init_changes_nothing`];
/// - [`reply_answer`] refuses.
pub(super) fn write(
    request: &HypercallRequest,
    input: &WriteInput<'_>,
    firmware: &str,
    row: &GameOsVirtualUartPort,
    sent: &SentRequest,
) -> HypercallDisposition {
    let outcome = match run(firmware, &sent.bytes, input.uart.av_reply_buffer()) {
        Ok(outcome) => outcome,
        Err(refusal) => return refuse(request, refusal),
    };
    if outcome.inits_audio && !audio_init_changes_nothing(input.storage) {
        return refuse(request, AUDIO_INIT_REFUSAL);
    }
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
        if !outcome.replies.is_empty() {
            answer.push_change(UartChange::AvRepliesWritten(outcome.replies));
        }
    }
    disposition
}

#[cfg(test)]
#[path = "tests/av_manager_tests.rs"]
mod tests;
