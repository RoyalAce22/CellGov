//! What the registers of the audio device hold when the GameOS partition
//! can first map the device, and the kernel loads that read them.
//!
//! At that time, each output is stopped.
//!
//! An offset is from the audio register base,
//! [`AUDIO_REGISTER_BASE`](crate::lv1::gpu::AUDIO_REGISTER_BASE).
//!
//! Facts: `topic:hw.audio_output.registers_at_start`,
//! `topic:hw.audio_output.register_fields`.

use super::audio_output::{
    ao_spd, channel_interrupt, dmac, AO_3WMCTRL, AO_SPDCTRL, AX_IS, AX_MCTRL, DMAC_CHANNELS,
    DMAC_KICK, INTR_0, INTR_EN_0,
};

/// The bit of a kick register that starts a transfer. It reads as 1 until
/// the transfer ends. Linux names it `PS3_AUDIO_KICK_REQUEST`.
pub const KICK_REQUEST: u32 = 1;

/// The field of a kick register that selects the event that the channel
/// waits for before its transfer. 0 is no event. Linux names it
/// `PS3_AUDIO_KICK_EVENT_MASK`.
pub const KICK_EVENT: u32 = 0x1F << 16;

/// The field of a kick register that shows the progress of the channel's
/// transfer. 0 is done. Linux names it `PS3_AUDIO_KICK_STATUS_MASK`.
pub const KICK_STATUS: u32 = 7 << 24;

/// The fields of a kick register. Each field is 0 in a channel that no
/// store kicked.
pub const KICK_FIELDS: u32 = KICK_REQUEST | KICK_EVENT | KICK_STATUS;

/// The field of a source or a destination register that names the memory of
/// the address. Linux names it `PS3_AUDIO_SOURCE_TARGET_MASK` and
/// `PS3_AUDIO_DEST_TARGET_MASK`.
pub const DMA_TARGET: u32 = 3;

/// The [`DMA_TARGET`] of a source in system memory.
pub const DMA_SOURCE_SYSTEM_MEMORY: u32 = 2;

/// The [`DMA_TARGET`] of a destination in the buffers of the outputs.
pub const DMA_DEST_AUDIO_FIFO: u32 = 1;

/// The bits of `INTR_0` and `INTR_EN_0`, one for each DMA channel.
pub const INTERRUPT_CHANNELS: u32 = {
    let mut bits = 0;
    let mut channel = 0;
    while channel < DMAC_CHANNELS {
        bits |= channel_interrupt(channel);
        channel += 1;
    }
    bits
};

/// The fields of `AX_MCTRL`: the mutes of all outputs, of each group and of
/// each output.
pub const AX_MCTRL_FIELDS: u32 = 0xE03F;

/// The fields of `AX_IS`, the status of the interrupts of the outputs. A
/// store of 1 to a bit clears it. Linux `sound/ppc/snd_ps3_reg.h` gives the
/// fields and this rule at `PS3_AUDIO_AX_IS`.
pub const AX_IS_FIELDS: u32 = 0x00CF_0CCF;

/// The bits of `AO_3WMCTRL` that start the three-wire outputs. Linux names
/// them `PS3_AUDIO_AO_3WMCTRL_ASOEN`.
pub const AO_3WMCTRL_ENABLES: u32 = 0xF << 28;

/// The bits of `AO_3WMCTRL` that show which three-wire outputs run. Linux
/// names them `PS3_AUDIO_AO_3WMCTRL_ASORUN`.
pub const AO_3WMCTRL_RUNNING: u32 = 0xF << 12;

/// The fields of `AO_3WMCTRL`: the enables, the clock select, the clock
/// divider, the running outputs, the two clock output disables and the
/// polarity.
pub const AO_3WMCTRL_FIELDS: u32 =
    AO_3WMCTRL_ENABLES | 1 << 24 | 0xF << 20 | AO_3WMCTRL_RUNNING | 0xD << 8;

/// The field of `AO_SPDCTRL` that selects the source of an S/PDIF output. 0
/// is the buffer of three-wire output 0. Linux names it
/// `PS3_AUDIO_AO_SPDCTRL_SPOSS_MASK`.
pub const AO_SPDCTRL_SOURCE: u32 = 3 << 16;

/// The fields of `AO_SPDCTRL`: the enable, the running bit, the clock
/// select, the clock divider, the source, the data format and width, and
/// the buffer reset, which always reads as 0.
pub const AO_SPDCTRL_FIELDS: u32 =
    1 << 31 | 1 << 27 | 1 << 24 | 0xF << 20 | AO_SPDCTRL_SOURCE | 0xB << 8 | 1;

/// What one register holds when the partition can first map the device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AudioRegisterStart {
    /// The offset of the register.
    pub register: u64,
    /// The documented fields of the register. No source gives the state of
    /// another bit.
    pub fields: u32,
    /// The value of the fields.
    pub value: u32,
}

/// The value of each control register that the kernel accesses when it
/// starts, stops or mutes the device, and of the two status registers that
/// its interrupt handler loads.
///
/// Facts: `topic:hw.audio_output.registers_at_start`.
pub const AUDIO_REGISTERS_AT_START: [AudioRegisterStart; 7] = [
    // lv1's GPU open stores 1 [OFW-4.93 lv1 a:0x21F5EC-0x21F600].
    AudioRegisterStart {
        register: INTR_EN_0,
        fields: INTERRUPT_CHANNELS,
        value: 1,
    },
    // The system manager stores 0x3003F [OFW-4.93 lv1 a:0x436F0C-0x436F20].
    AudioRegisterStart {
        register: AX_MCTRL,
        fields: AX_MCTRL_FIELDS,
        value: 0x3F,
    },
    // The system manager stores 0x400100 [OFW-4.93 lv1 a:0x436F24-0x436F7C].
    AudioRegisterStart {
        register: AO_3WMCTRL,
        fields: AO_3WMCTRL_FIELDS,
        value: 0x40_0100,
    },
    // The system manager stores 0x400801 [OFW-4.93 lv1 a:0x436F30-0x436F94],
    // whose bit 0 is the buffer reset.
    AudioRegisterStart {
        register: ao_spd(0, AO_SPDCTRL),
        fields: AO_SPDCTRL_FIELDS,
        value: 0x40_0800,
    },
    AudioRegisterStart {
        register: ao_spd(1, AO_SPDCTRL),
        fields: AO_SPDCTRL_FIELDS,
        value: 0x40_0800,
    },
    // No store kicked a channel, so no transfer ended.
    AudioRegisterStart {
        register: INTR_0,
        fields: INTERRUPT_CHANNELS,
        value: 0,
    },
    // The system manager stores 0xCCCF0CCF [OFW-4.93 lv1 a:0x436F28-0x436F64],
    // which clears each bit, and no output runs after that.
    AudioRegisterStart {
        register: AX_IS,
        fields: AX_IS_FIELDS,
        value: 0,
    },
];

/// A load of an audio register by one instruction of the kernel's driver.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AudioRegisterRead {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The offset of the register. For a kick register, the instruction
    /// loads the register of each DMA channel, and this is the offset at
    /// channel 0.
    pub register: u64,
    /// The effective address of the load instruction.
    pub reader: u64,
    /// The bits of the loaded word that the driver uses or stores back, of
    /// the register's fields.
    pub kept: u32,
}

/// Each load that the driver's stop, its mute and its interrupt handler make
/// while no output runs.
///
/// The handler loads more registers when a bit of `AX_IS` is set. Those loads
/// are not here, because only a running output sets such a bit.
///
/// Facts: `topic:hw.audio_output.driver_functions`.
pub const AUDIO_REGISTER_READS: &[AudioRegisterRead] = &[
    // The handler stores each status word back, which clears its bits.
    // [OFW-4.93 lv2_kernel a:0x80000000001199C0-0x80000000001199CC]
    AudioRegisterRead {
        firmware: "4.93",
        register: AX_IS,
        reader: 0x8000_0000_0011_99C0,
        kept: AX_IS_FIELDS,
    },
    AudioRegisterRead {
        firmware: "4.93",
        register: INTR_0,
        reader: 0x8000_0000_0011_99C4,
        kept: INTERRUPT_CHANNELS,
    },
    // The wait of the stop for the idle state of each channel.
    // [OFW-4.93 lv2_kernel a:0x80000000001194B4-0x80000000001194D4]
    AudioRegisterRead {
        firmware: "4.93",
        register: dmac(0, DMAC_KICK),
        reader: 0x8000_0000_0011_94C8,
        kept: KICK_REQUEST,
    },
    // The mute of the three-wire outputs.
    // [OFW-4.93 lv2_kernel a:0x8000000000119174-0x8000000000119184]
    AudioRegisterRead {
        firmware: "4.93",
        register: AX_MCTRL,
        reader: 0x8000_0000_0011_9174,
        kept: AX_MCTRL_FIELDS,
    },
    // The mute of the S/PDIF outputs.
    // [OFW-4.93 lv2_kernel a:0x80000000001191A4-0x80000000001191D0]
    AudioRegisterRead {
        firmware: "4.93",
        register: AX_MCTRL,
        reader: 0x8000_0000_0011_91A8,
        kept: AX_MCTRL_FIELDS,
    },
    // The stop of the three-wire outputs, and its wait.
    // [OFW-4.93 lv2_kernel a:0x8000000000119224-0x8000000000119234]
    AudioRegisterRead {
        firmware: "4.93",
        register: AO_3WMCTRL,
        reader: 0x8000_0000_0011_9224,
        kept: AO_3WMCTRL_FIELDS,
    },
    // [OFW-4.93 lv2_kernel a:0x8000000000119284-0x800000000011929C]
    AudioRegisterRead {
        firmware: "4.93",
        register: AO_3WMCTRL,
        reader: 0x8000_0000_0011_9290,
        kept: AO_3WMCTRL_RUNNING,
    },
    // The tests of the source of each S/PDIF output. The driver changes
    // the control only for an output whose source is its own buffer.
    // [OFW-4.93 lv2_kernel a:0x8000000000119238-0x8000000000119248]
    AudioRegisterRead {
        firmware: "4.93",
        register: ao_spd(0, AO_SPDCTRL),
        reader: 0x8000_0000_0011_9238,
        kept: AO_SPDCTRL_SOURCE,
    },
    // [OFW-4.93 lv2_kernel a:0x800000000011924C-0x8000000000119260]
    AudioRegisterRead {
        firmware: "4.93",
        register: ao_spd(1, AO_SPDCTRL),
        reader: 0x8000_0000_0011_924C,
        kept: AO_SPDCTRL_SOURCE,
    },
];

#[cfg(test)]
#[path = "tests/audio_register_tests.rs"]
mod tests;
