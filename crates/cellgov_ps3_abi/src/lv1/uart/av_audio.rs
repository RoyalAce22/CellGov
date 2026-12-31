//! What the AV manager's commands do to the mute control of the audio
//! device.
//!
//! Facts: `topic:lv1.uart.av_manager`.

use crate::hw::audio_register::{AUDIO_REGISTERS_AT_START, AX_MCTRL_FIELDS};
use crate::lv2::uart::{
    PS3AV_AVPORT_AVMULTI_0, PS3AV_AVPORT_AVMULTI_1, PS3AV_AVPORT_HDMI_0, PS3AV_AVPORT_HDMI_1,
    PS3AV_AVPORT_SPDIF_0, PS3AV_AVPORT_SPDIF_1, PS3AV_CID_AUDIO_ACTIVE, PS3AV_CID_AUDIO_INACTIVE,
    PS3AV_CID_AUDIO_INIT, PS3AV_CID_AUDIO_MUTE,
};

/// The offset of the AV port, one byte, in an `AUDIO_MUTE` command
/// [OFW-4.93 lv1 a:0x436CB8].
pub const AV_AUDIO_MUTE_PORT_OFFSET: usize = 8;

/// The offset of the byte in an `AUDIO_MUTE` command that mutes the port
/// when it is not 0 [OFW-4.93 lv1 a:0x436D28].
pub const AV_AUDIO_MUTE_VALUE_OFFSET: usize = 12;

/// The bits of the mute control that mute the three-wire outputs
/// [OFW-4.93 lv1 a:0x43629C-0x4362AC].
pub const AV_MUTE_THREE_WIRE: u32 = 0xF;

/// The bit of the mute control that mutes S/PDIF output 0
/// [OFW-4.93 lv1 a:0x43648C-0x43649C].
pub const AV_MUTE_SPDIF_0: u32 = 1 << 5;

/// The bit of the mute control that mutes S/PDIF output 1
/// [OFW-4.93 lv1 a:0x4364A0-0x4364B0].
pub const AV_MUTE_SPDIF_1: u32 = 1 << 4;

/// The value that the AV manager's register set-up stores in the mute
/// control.
const MUTE_AT_START: u32 = AV_MUTE_THREE_WIRE | AV_MUTE_SPDIF_0 | AV_MUTE_SPDIF_1;

const _: () = assert!(
    AUDIO_REGISTERS_AT_START[1].fields == AX_MCTRL_FIELDS
        && AUDIO_REGISTERS_AT_START[1].value == MUTE_AT_START,
    "AUDIO_INIT stores the value that the mute control has at the start"
);

/// The value of the mute control after the AV manager ran the command with
/// the id `id`, where `mute` is the value before it.
///
/// `read` holds the bytes from the start of the command to the end of the
/// AV manager's read. `None` means that `read` ends before a byte that the
/// command needs.
///
/// The commands change these bits:
/// - `AUDIO_INIT` sets the value that the mute control has at the start
///   [OFW-4.93 lv1 a:0x436F0C-0x436F20].
/// - `AUDIO_MUTE` sets or clears the bits of its AV port, and no bit for a
///   value that is not an AV port. The HDMI and AV multi ports name the
///   three-wire outputs [OFW-4.93 lv1 a:0x436CB8-0x436D30].
/// - `AUDIO_ACTIVE` clears the bits of the three-wire outputs and of S/PDIF
///   output 1, for each value of its word
///   [OFW-4.93 lv1 a:0x4373E0-0x4373F4].
/// - `AUDIO_INACTIVE` sets the bits that `AUDIO_ACTIVE` clears, for each
///   value of its word. Bit 31 of the word changes only whether the command
///   keeps the modes of the outputs [OFW-4.93 lv1 a:0x437740-0x437760]
///   [OFW-4.93 lv1 a:0x4374D8-0x437510].
/// - No other command changes a bit.
pub fn av_mute_after(id: u32, read: &[u8], mute: u32) -> Option<u32> {
    let (bits, muted) = match id {
        PS3AV_CID_AUDIO_INIT => return Some(MUTE_AT_START),
        PS3AV_CID_AUDIO_MUTE => {
            let port = u16::from(*read.get(AV_AUDIO_MUTE_PORT_OFFSET)?);
            let muted = *read.get(AV_AUDIO_MUTE_VALUE_OFFSET)? != 0;
            (mute_bits(port), muted)
        }
        PS3AV_CID_AUDIO_ACTIVE => (AV_MUTE_THREE_WIRE | AV_MUTE_SPDIF_1, false),
        PS3AV_CID_AUDIO_INACTIVE => (AV_MUTE_THREE_WIRE | AV_MUTE_SPDIF_1, true),
        _ => return Some(mute),
    };
    Some(if muted { mute | bits } else { mute & !bits })
}

/// The bits of the mute control for the AV port `port` of an `AUDIO_MUTE`
/// command.
fn mute_bits(port: u16) -> u32 {
    match port {
        PS3AV_AVPORT_HDMI_0
        | PS3AV_AVPORT_HDMI_1
        | PS3AV_AVPORT_AVMULTI_0
        | PS3AV_AVPORT_AVMULTI_1 => AV_MUTE_THREE_WIRE,
        PS3AV_AVPORT_SPDIF_0 => AV_MUTE_SPDIF_0,
        PS3AV_AVPORT_SPDIF_1 => AV_MUTE_SPDIF_1,
        _ => 0,
    }
}
