//! The AV manager's command `AVB_PARAM`, which holds parts that set the
//! video mode of heads and of AV outputs.
//!
//! Each part has the header of a command. The video parts come first, then
//! the AV parts, then the audio parts [OFW-4.93 lv1 a:0x43F694-0x43FA50].
//!
//! In this module, `read` holds the bytes from the start of a command to the
//! end of the AV manager's read.
//!
//! Facts: `topic:lv1.uart.av_manager`.

use crate::lv2::uart::{
    PS3AV_AVPORT_AVMULTI_0, PS3AV_AVPORT_AVMULTI_1, PS3AV_AVPORT_HDMI_0, PS3AV_AVPORT_HDMI_1,
    PS3AV_PKT_INC_AVSET_LEN,
};

/// The offsets of the counts of video parts, AV parts and audio parts, each a
/// halfword, with the most parts of each kind
/// [OFW-4.93 lv1 a:0x43EAAC-0x43EAD8].
const PART_COUNTS: [(usize, u16); 3] = [(VIDEO_PARTS_OFFSET, 2), (AV_PARTS_OFFSET, 4), (14, 4)];

const VIDEO_PARTS_OFFSET: usize = 8;
const AV_PARTS_OFFSET: usize = 12;

/// The offset of the output format, a word, in a video part
/// [OFW-4.93 lv1 a:0x43F6F4] [OFW-4.93 lv1 a:0x457FF8-0x458008].
const OUTPUT_FORMAT_OFFSET: usize = 32;

/// The highest version of a video part in which the AV manager changes fields
/// before it reads the later parts [OFW-4.93 lv1 a:0x43F76C-0x43F784].
const CHANGED_VERSION_MAX: u16 = 0x204;

/// The end of the last field that the AV manager changes in such a video part
/// [OFW-4.93 lv1 a:0x43F754-0x43F784].
const CHANGED_FIELDS_END: usize = 48;

/// The offset of the AV port, a halfword, in an AV part
/// [OFW-4.93 lv1 a:0x4416FC].
const PORT_OFFSET: usize = 8;

/// The offset of the video mode, a halfword, in an AV part
/// [OFW-4.93 lv1 a:0x441748] [OFW-4.93 lv1 a:0x441830].
const VIDEO_MODE_OFFSET: usize = 10;

/// The highest video mode of an AV part [OFW-4.93 lv1 a:0x441750]
/// [OFW-4.93 lv1 a:0x441838].
const VIDEO_MODE_MAX: u16 = 0x17;

/// The video modes that the AV manager accepts for an AV multi output, one
/// bit for each mode [OFW-4.93 lv1 a:0x441220-0x44133C]
/// [OFW-4.93 lv1 a:0x47213C-0x472198].
const AV_MULTI_VIDEO_MODES: u32 = 0x1FFF | 1 << 18;

/// The highest video mode of an HDMI output that does not make the AV manager
/// send more messages after the one with the AV parts
/// [OFW-4.93 lv1 a:0x441918-0x441924].
const NO_LATER_MESSAGE_MODE_MAX: u16 = 0x12;

/// The offset of the byte that holds the bits of [`LATER_MESSAGE_FLAGS`] in an
/// AV part of an HDMI output [OFW-4.93 lv1 a:0x441930-0x44193C].
const FLAGS_OFFSET: usize = 21;

/// The bits for which the AV manager sends more messages after the one with
/// the AV parts [OFW-4.93 lv1 a:0x441930-0x44193C]
/// [OFW-4.93 lv1 a:0x4419EC-0x441A00].
const LATER_MESSAGE_FLAGS: u8 = 1 << 1 | 1 << 2;

/// The AV outputs of the console that CellGov declares, as a count of AV
/// parts.
const DECLARED_OUTPUTS: u16 = 2;

/// The value of [`av_param_bytes`] for a command with too many parts. It is
/// more than the bytes of one read, so the status is
/// [`AV_STATUS_LENGTH`](super::AV_STATUS_LENGTH).
pub const AV_PARAM_TOO_MANY_PARTS: usize = 0xFFFF;

/// The bytes that the AV manager takes as the length of the `AVB_PARAM`
/// command at the start of `read`: its counts and each part
/// [OFW-4.93 lv1 a:0x43EAAC-0x43EB98]. `None` means that `read` ends before a
/// count or before the length of a part.
///
/// The value is the low halfword of the length, which is all that the AV
/// manager compares. The AV manager does not check the length of a command for
/// which the value is 0 [OFW-4.93 lv1 a:0x439954-0x43996C].
pub fn av_param_bytes(read: &[u8]) -> Option<usize> {
    let mut parts = 0;
    for (offset, most) in PART_COUNTS {
        let count = halfword(read, offset)?;
        if count > most {
            return Some(AV_PARAM_TOO_MANY_PARTS);
        }
        parts += count;
    }
    let mut end = PS3AV_PKT_INC_AVSET_LEN;
    for _ in 0..parts {
        end += part_bytes(read.get(end..)?)?;
    }
    Some(end & 0xFFFF)
}

/// What the AV manager does with an `AVB_PARAM` command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AvParam {
    /// It sends the AV parts to the HDMI controller, and the reply waits
    /// for the controller [OFW-4.93 lv1 a:0x43FA94-0x43FACC].
    Sent,
    /// It replies at once with the status
    /// [`PS3AV_STATUS_INVALID_AV_PARAM`](crate::lv2::uart::PS3AV_STATUS_INVALID_AV_PARAM),
    /// because the port or the video mode of an AV part is not valid
    /// [OFW-4.93 lv1 a:0x43F6B0-0x43F6C4].
    InvalidAvPart,
    /// It reads past the end of the read.
    Split,
    /// The command has no AV part. The status then comes from the checks
    /// of the other parts, which this module does not hold.
    NoAvPart,
    /// A video part of an old version is so short that the AV manager changes
    /// bytes after the part [OFW-4.93 lv1 a:0x43F754-0x43F784].
    ChangedBytes,
    /// A video part has an output format other than 0. The status of a later
    /// `VIDEO_FORMAT` depends on that format.
    OutputFormat,
    /// An AV part is for an output that the declared console does not have,
    /// or the command has more AV parts than that console has outputs.
    OtherOutput,
    /// An AV part of an HDMI output has a video mode above 0x12, or has bit 1
    /// or bit 2 of the byte at +21 set. The AV manager then sends more
    /// messages to the HDMI controller after the one with the AV parts
    /// [OFW-4.93 lv1 a:0x43DFB0-0x43E060], and drops the answer to that one
    /// [OFW-4.93 lv1 a:0x4380C8-0x438164]. So the status comes from the answer
    /// to a later message.
    LaterMessages,
}

/// What the AV manager does with the `AVB_PARAM` command at the start of
/// `read`, whose length passes the check against [`av_param_bytes`].
///
/// The status of a command with an AV part does not depend on its video
/// parts and its audio parts [OFW-4.93 lv1 a:0x43F894-0x43F8B4]
/// [OFW-4.93 lv1 a:0x43FA00-0x43FA5C].
pub fn av_param(read: &[u8]) -> AvParam {
    outcome(read).unwrap_or(AvParam::Split)
}

fn outcome(read: &[u8]) -> Option<AvParam> {
    let av_parts = halfword(read, AV_PARTS_OFFSET)?;
    if av_parts == 0 {
        return Some(AvParam::NoAvPart);
    }
    let mut part = read.get(PS3AV_PKT_INC_AVSET_LEN..)?;
    for _ in 0..halfword(read, VIDEO_PARTS_OFFSET)? {
        let bytes = part_bytes(part)?;
        if halfword(part, 0)? <= CHANGED_VERSION_MAX && bytes < CHANGED_FIELDS_END {
            return Some(AvParam::ChangedBytes);
        }
        let format = part.get(OUTPUT_FORMAT_OFFSET..)?.first_chunk()?;
        if u32::from_be_bytes(*format) != 0 {
            return Some(AvParam::OutputFormat);
        }
        part = part.get(bytes..)?;
    }
    let mut other_output = av_parts > DECLARED_OUTPUTS;
    for _ in 0..av_parts.min(DECLARED_OUTPUTS) {
        let port = halfword(part, PORT_OFFSET)?;
        let mode = halfword(part, VIDEO_MODE_OFFSET)?;
        let accepted = match port {
            PS3AV_AVPORT_HDMI_0 | PS3AV_AVPORT_HDMI_1 => mode <= VIDEO_MODE_MAX,
            PS3AV_AVPORT_AVMULTI_0 | PS3AV_AVPORT_AVMULTI_1 => {
                mode <= VIDEO_MODE_MAX && AV_MULTI_VIDEO_MODES >> mode & 1 != 0
            }
            _ => false,
        };
        if !accepted {
            return Some(AvParam::InvalidAvPart);
        }
        // When a later part is not valid, the AV manager sends no message, but
        // a later command then sends these messages.
        if matches!(port, PS3AV_AVPORT_HDMI_0 | PS3AV_AVPORT_HDMI_1)
            && (mode > NO_LATER_MESSAGE_MODE_MAX
                || part.get(FLAGS_OFFSET)? & LATER_MESSAGE_FLAGS != 0)
        {
            return Some(AvParam::LaterMessages);
        }
        other_output |= port == PS3AV_AVPORT_HDMI_1 || port == PS3AV_AVPORT_AVMULTI_1;
        part = part.get(part_bytes(part)?..)?;
    }
    Some(if other_output {
        AvParam::OtherOutput
    } else {
        AvParam::Sent
    })
}

/// The bytes of the part at the start of `part`: the halfword at +2, plus 4
/// [OFW-4.93 lv1 a:0x43F86C-0x43F87C].
fn part_bytes(part: &[u8]) -> Option<usize> {
    Some(usize::from(halfword(part, 2)?) + 4)
}

fn halfword(bytes: &[u8], offset: usize) -> Option<u16> {
    let halfword = bytes.get(offset..)?.first_chunk()?;
    Some(u16::from_be_bytes(*halfword))
}
