//! The description of the display on an output, which is the body of the
//! AV manager's reply to `AV_GET_MONITOR_INFO`.
//!
//! The AV manager builds the description of a display on an HDMI output from
//! the EDID that the HDMI controller read. The AV multi output has no EDID,
//! so the AV manager holds a fixed description of it.
//!
//! Facts: `topic:lv1.uart.av_manager`.

use crate::lv2::uart::monitor_info::{
    AUDIO_BLOCK_OFFSET, AVPORT_OFFSET, COLOR_COORD_COUNT, COLOR_COORD_OFFSET, COLOR_COORD_SIZE,
    CS_RGB_OFFSET, CS_YUV422_OFFSET, CS_YUV444_OFFSET, GAMMA_OFFSET, MONITOR_TYPE_OFFSET,
    NUM_AUDIO_BLOCK_OFFSET, RES_TABLE_OFFSET, RES_TABLE_SIZE, RES_WORD_SIZE, SPEAKER_INFO_OFFSET,
};
use crate::lv2::uart::{
    PS3AV_AVPORT_AVMULTI_0, PS3AV_CS_SUPPORTED, PS3AV_MONITOR_INFO_HDMI_LEN,
    PS3AV_MONITOR_INFO_LEN, PS3AV_MONITOR_TYPE_AVMULTI, PS3AV_MONITOR_TYPE_HDMI,
    PS3AV_MON_INFO_AUDIO_TYPE_LPCM,
};

/// The offset of the AV port, a halfword, in an `AV_GET_MONITOR_INFO`
/// command [OFW-4.93 lv1 a:0x4488AC] and in an `AV_GET_BKSV_LIST` command
/// [OFW-4.93 lv1 a:0x446FCC].
pub const AV_MONITOR_PORT_OFFSET: usize = 8;

/// The status of the reply to an `AV_GET_MONITOR_INFO` command for a port
/// that is not an HDMI output and not the first AV multi output
/// [OFW-4.93 lv1 a:0x4488D8-0x4488EC], and to an `AV_GET_BKSV_LIST` command
/// for a port that is not an HDMI output [OFW-4.93 lv1 a:0x446FCC-0x446FE4].
pub const AV_STATUS_MONITOR_PORT: u32 = 4;

/// The audio block that the AV manager gives for the AV multi output: LPCM
/// with two channels [OFW-4.93 lv1 a:0x447FF8-0x44801C].
pub const AV_MULTI_AUDIO_BLOCK: [u8; 4] = [PS3AV_MON_INFO_AUDIO_TYPE_LPCM, 2, 0x7F, 7];

/// The speaker byte that the AV manager gives for the AV multi output
/// [OFW-4.93 lv1 a:0x448014].
pub const AV_MULTI_SPEAKERS: u8 = 1;

/// A display that the HDMI controller reports as an HDMI display
/// [OFW-4.93 lv1 a:0x4482FC-0x44831C].
///
/// The AV manager takes each field from the display's EDID.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AvDisplay {
    /// The 60 Hz modes, as `PS3AV_RESBIT_*` bits
    /// [OFW-4.93 lv1 a:0x4470A4-0x4470D0].
    pub modes_60: u32,
    /// The 60 Hz modes that the EDID marks as native
    /// [OFW-4.93 lv1 a:0x4470D4-0x4470E4].
    pub native_60: u32,
    /// The x and y of red, green, blue and white, as 10-bit fractions
    /// [OFW-4.93 lv1 a:0x44832C-0x4483B4].
    pub chromaticity: [u16; COLOR_COORD_COUNT],
    /// The gamma in hundredths [OFW-4.93 lv1 a:0x4483B8-0x4483C0].
    pub gamma: u32,
    /// The byte of the speaker allocation [OFW-4.93 lv1 a:0x447960-0x447964].
    pub speakers: u8,
    /// The one audio block: the format, the most channels, the sample rates
    /// and the sample sizes [OFW-4.93 lv1 a:0x4474E0-0x44751C].
    pub audio: [u8; 4],
}

impl AvDisplay {
    /// The description of this display on the AV port `port`.
    ///
    /// The other bytes of the description are 0. That is the description of
    /// a display with these properties:
    /// - no maker, no product and no name;
    /// - no size;
    /// - no 50 Hz mode, no computer mode and no 3D mode;
    /// - no color space other than RGB, and no wide color gamut;
    /// - no `supported_ai` flag and no content type, which is what the AV
    ///   manager stores for an EDID whose HDMI block has only 5 bytes
    ///   [OFW-4.93 lv1 a:0x4475A4-0x44761C].
    pub fn info(&self, port: u8) -> [u8; PS3AV_MONITOR_INFO_HDMI_LEN] {
        let mut info = [0; PS3AV_MONITOR_INFO_HDMI_LEN];
        info[AVPORT_OFFSET] = port;
        // [OFW-4.93 lv1 a:0x4482FC-0x44831C]
        info[MONITOR_TYPE_OFFSET] = PS3AV_MONITOR_TYPE_HDMI;
        put(&mut info, RES_TABLE_OFFSET, &self.modes_60.to_be_bytes());
        let native = RES_TABLE_OFFSET + RES_WORD_SIZE;
        put(&mut info, native, &self.native_60.to_be_bytes());
        // [OFW-4.93 lv1 a:0x44866C-0x44867C]
        info[CS_RGB_OFFSET] = PS3AV_CS_SUPPORTED;
        for (i, value) in self.chromaticity.iter().enumerate() {
            let offset = COLOR_COORD_OFFSET + i * COLOR_COORD_SIZE;
            put(&mut info, offset, &value.to_be_bytes());
        }
        put(&mut info, GAMMA_OFFSET, &self.gamma.to_be_bytes());
        put_audio(&mut info, self.speakers, self.audio);
        info
    }
}

/// The description that the AV manager gives for the AV multi output of a
/// console with `outputs` AV multi outputs [OFW-4.93 lv1 a:0x447F64-0x448048].
///
/// The AV manager sets the first 204 bytes. It leaves the last four as they
/// are in its reply buffer [OFW-4.93 lv1 a:0x4471CC-0x4471E8], which holds
/// earlier replies. They are 0 here, and the caller stores the bytes that the
/// buffer holds.
///
/// Facts: `lv1.uart.av_manager.reply_buffer_kept`,
/// `lv1.uart.av_manager.reply_buffer_new`,
/// `lv2.uart.monitor_descriptor_size`.
pub fn av_multi_monitor_info(outputs: u8) -> [u8; PS3AV_MONITOR_INFO_LEN] {
    let mut info = [0; PS3AV_MONITOR_INFO_LEN];
    info[AVPORT_OFFSET] = PS3AV_AVPORT_AVMULTI_0 as u8;
    info[MONITOR_TYPE_OFFSET] = PS3AV_MONITOR_TYPE_AVMULTI;
    let every_mode = u32::MAX.to_be_bytes();
    put(&mut info, RES_TABLE_OFFSET, &every_mode);
    put(&mut info, RES_TABLE_OFFSET + RES_TABLE_SIZE, &every_mode);
    if outputs == 1 {
        let computer_modes = RES_TABLE_OFFSET + 3 * RES_TABLE_SIZE;
        put(&mut info, computer_modes, &every_mode);
        info[CS_RGB_OFFSET] = PS3AV_CS_SUPPORTED;
    }
    info[CS_YUV444_OFFSET] = PS3AV_CS_SUPPORTED;
    info[CS_YUV422_OFFSET] = PS3AV_CS_SUPPORTED;
    put_audio(&mut info, AV_MULTI_SPEAKERS, AV_MULTI_AUDIO_BLOCK);
    info
}

fn put(info: &mut [u8], offset: usize, bytes: &[u8]) {
    info[offset..offset + bytes.len()].copy_from_slice(bytes);
}

fn put_audio(info: &mut [u8], speakers: u8, block: [u8; 4]) {
    info[SPEAKER_INFO_OFFSET] = speakers;
    put(info, NUM_AUDIO_BLOCK_OFFSET, &1u16.to_be_bytes());
    put(info, AUDIO_BLOCK_OFFSET, &block);
}
