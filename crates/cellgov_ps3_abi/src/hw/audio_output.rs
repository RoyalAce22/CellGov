//! The census of the 4.93 kernel's audio path: the syscalls, kernel
//! functions, audio registers, hypercalls and DMA from a title's
//! `sys_rsxaudio` calls down to the audio device behind lv1.
//!
//! Each row of [`AUDIO_PATH`] names one step and the evidence that
//! settles it ([`Evidence`]). No row is run-observed: the boot of the
//! 4.93 kernel stops before a title runs. For the AV manager, the census
//! lists only the virtual UART syscalls 368 and 369.
//!
//! Facts: `docs/reference/facts/hw/audio_output.md`, section
//! `The audio path`.

pub use super::controller_input::Evidence;

/// The offset of the interrupt status of the DMA channels from the audio
/// register base. Linux `sound/ppc/snd_ps3_reg.h` names it
/// `PS3_AUDIO_INTR_0`.
pub const INTR_0: u64 = 0x100;

/// The offset of the interrupt enable of the DMA channels. Linux names it
/// `PS3_AUDIO_INTR_EN_0`.
pub const INTR_EN_0: u64 = 0x140;

/// The offset of the registers of DMA channel 0. Channel n is at this
/// offset plus n times [`DMAC_STRIDE`]. Linux names it
/// `PS3_AUDIO_DMAC_REGBASE`.
pub const DMAC_BASE: u64 = 0x210;

/// The distance between the registers of two DMA channels.
pub const DMAC_STRIDE: u64 = 0x20;

/// The number of DMA channels. Linux `sound/ppc/snd_ps3_reg.h` gives
/// channels 0 to 9.
pub const DMAC_CHANNELS: u64 = 10;

/// The offset of a channel's kick register from the channel's registers.
/// Linux names it `PS3_AUDIO_KICK`.
pub const DMAC_KICK: u64 = 0x0;

/// The offset of a channel's source address. Linux names it
/// `PS3_AUDIO_SOURCE`.
pub const DMAC_SOURCE: u64 = 0x4;

/// The offset of a channel's destination. Linux names it
/// `PS3_AUDIO_DEST`.
pub const DMAC_DEST: u64 = 0x8;

/// The offset of a channel's transfer size. Linux names it
/// `PS3_AUDIO_DMASIZE`.
pub const DMAC_DMASIZE: u64 = 0xC;

/// The offset of the mute control. Linux names it `PS3_AUDIO_AX_MCTRL`.
pub const AX_MCTRL: u64 = 0x4000;

/// The offset of the register that Linux names `PS3_AUDIO_AX_ISBP`.
pub const AX_ISBP: u64 = 0x4004;

/// The offset of the register that Linux names `PS3_AUDIO_AX_AOBP`.
pub const AX_AOBP: u64 = 0x4008;

/// The offset of the audio port interrupt status. Linux names it
/// `PS3_AUDIO_AX_IS`.
pub const AX_IS: u64 = 0x4018;

/// The offset of the three-wire master control. Linux names it
/// `PS3_AUDIO_AO_3WMCTRL`.
pub const AO_3WMCTRL: u64 = 0x6004;

/// The offset of the registers of S/PDIF output 0. Output n is at this
/// offset plus n times [`AO_SPD_STRIDE`]. Linux names it
/// `PS3_AUDIO_AO_SPD_REGBASE`.
pub const AO_SPD_BASE: u64 = 0x7200;

/// The distance between the registers of the two S/PDIF outputs.
pub const AO_SPD_STRIDE: u64 = 0x200;

/// The offset of an S/PDIF output's control from its registers. Linux
/// names it `PS3_AUDIO_AO_SPDCTRL`.
pub const AO_SPDCTRL: u64 = 0x0;

/// The offset of an S/PDIF output's first channel-status word. Linux
/// names it `PS3_AUDIO_AO_SPDCS`.
pub const AO_SPDCS: u64 = 0x34;

/// The offset of register `register` of DMA channel `channel`.
pub const fn dmac(channel: u64, register: u64) -> u64 {
    DMAC_BASE + DMAC_STRIDE * channel + register
}

/// The offset of register `register` of S/PDIF output `output`.
pub const fn ao_spd(output: u64, register: u64) -> u64 {
    AO_SPD_BASE + AO_SPD_STRIDE * output + register
}

/// The bit of DMA channel `channel` in [`INTR_0`] and [`INTR_EN_0`].
/// Linux names it `PS3_AUDIO_INTR_0_CHAN`.
pub const fn channel_interrupt(channel: u64) -> u32 {
    1 << (channel * 2)
}

/// The bytes that one kick of a channel moves for the [`DMAC_DMASIZE`]
/// value `dmasize`. Linux `sound/ppc/snd_ps3_reg.h` gives the value as
/// the number of 128-byte blocks minus 1, in bits 6 to 0.
pub const fn dma_bytes(dmasize: u32) -> u32 {
    ((dmasize & 0x7F) + 1) * 128
}

/// Each named register of the audio device that the kernel accesses, with
/// the DMA channel registers at channel 0 and the S/PDIF registers at
/// output 0.
pub const AUDIO_REGISTERS: &[u64] = &[
    INTR_0,
    INTR_EN_0,
    dmac(0, DMAC_KICK),
    dmac(0, DMAC_SOURCE),
    dmac(0, DMAC_DEST),
    dmac(0, DMAC_DMASIZE),
    AX_MCTRL,
    AX_ISBP,
    AX_AOBP,
    AX_IS,
    AO_3WMCTRL,
    ao_spd(0, AO_SPDCTRL),
    ao_spd(0, AO_SPDCS),
];

/// The value that the kernel's start of processing stores to
/// [`INTR_EN_0`] [OFW-4.93 lv2_kernel a:0x800000000011972C-0x800000000011973C].
pub const START_INTERRUPT_ENABLE: u32 = 0x1041;

/// One output port of the device, as the kernel's driver drives it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AudioPort {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The port number that the driver passes on a completed block.
    pub port: u32,
    /// The DMA channel whose completion interrupt the driver handles.
    pub interrupt_channel: u64,
    /// The two DMA channels that the start of processing kicks.
    pub start_channels: [u64; 2],
    /// The value that the start stores to [`DMAC_DEST`] of each start
    /// channel.
    pub start_dest: u32,
    /// The value that the start stores to [`DMAC_DMASIZE`] of each start
    /// channel.
    pub start_dmasize: u32,
}

/// The three output ports of the 4.93 kernel's driver.
///
/// Facts: `docs/reference/facts/hw/audio_output.md`, section
/// `AUDIO_PORTS`.
pub const AUDIO_PORTS: &[AudioPort] = &[
    // [OFW-4.93 lv2_kernel a:0x8000000000119818-0x8000000000119838]
    // [OFW-4.93 lv2_kernel a:0x80000000001197A4-0x80000000001197AC]
    // [OFW-4.93 lv2_kernel a:0x8000000000119A98-0x8000000000119AA0]
    // [OFW-4.93 lv2_kernel a:0x8000000000119BD4-0x8000000000119BE0]
    AudioPort {
        firmware: "4.93",
        port: 0,
        interrupt_channel: 0,
        start_channels: [1, 2],
        start_dest: 0x1001,
        start_dmasize: 31,
    },
    // [OFW-4.93 lv2_kernel a:0x800000000011985C-0x800000000011987C]
    // [OFW-4.93 lv2_kernel a:0x80000000001197C0-0x80000000001197C8]
    // [OFW-4.93 lv2_kernel a:0x8000000000119AA4-0x8000000000119AAC]
    // [OFW-4.93 lv2_kernel a:0x8000000000119B80-0x8000000000119B8C]
    AudioPort {
        firmware: "4.93",
        port: 1,
        interrupt_channel: 3,
        start_channels: [4, 5],
        start_dest: 0x2001,
        start_dmasize: 7,
    },
    // [OFW-4.93 lv2_kernel a:0x800000000011989C-0x80000000001198BC]
    // [OFW-4.93 lv2_kernel a:0x80000000001197D8-0x80000000001197E0]
    // [OFW-4.93 lv2_kernel a:0x8000000000119AB0-0x8000000000119AB8]
    // [OFW-4.93 lv2_kernel a:0x8000000000119AD8-0x8000000000119AE4]
    AudioPort {
        firmware: "4.93",
        port: 2,
        interrupt_channel: 6,
        start_channels: [7, 8],
        start_dest: 0x2401,
        start_dmasize: 7,
    },
];

/// One step of the audio path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioStep {
    /// A syscall that a firmware module makes, with the kernel's handler.
    Syscall {
        /// The syscall number.
        number: u32,
        /// The effective address of the kernel's handler.
        handler: u64,
    },
    /// A function of the kernel's audio driver.
    KernelCode {
        /// The effective address of the function.
        function: u64,
    },
    /// A kernel load or store of one audio register.
    Register {
        /// The offset of the register from the audio register base. An
        /// access whose channel or output is in a register gives the
        /// offset at channel 0 or output 0.
        register: u64,
        /// The effective address of the load or store instruction.
        instruction: u64,
    },
    /// An lv1 hypercall that the audio path makes.
    Hypercall {
        /// The hypercall number.
        number: u64,
        /// The effective address of the `sc` instruction.
        site: u64,
    },
    /// The I/O segment through which the device reads the samples.
    Dma,
}

/// One row of the census.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AudioPathRow {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The step.
    pub step: AudioStep,
    /// What settles the step.
    pub evidence: Evidence,
}

/// The constructor of a 4.93 row that a reading of the kernel settles.
const fn read(step: AudioStep) -> AudioPathRow {
    AudioPathRow {
        firmware: "4.93",
        step,
        evidence: Evidence::DisassemblyRead,
    }
}

const fn syscall(number: u32, handler: u64) -> AudioPathRow {
    read(AudioStep::Syscall { number, handler })
}

const fn function(function: u64) -> AudioPathRow {
    read(AudioStep::KernelCode { function })
}

const fn register(register: u64, instruction: u64) -> AudioPathRow {
    read(AudioStep::Register {
        register,
        instruction,
    })
}

const fn hypercall(number: u64, site: u64) -> AudioPathRow {
    read(AudioStep::Hypercall { number, site })
}

/// The steps of the 4.93 kernel's audio path, from the title's side down
/// to the device.
///
/// Facts: `docs/reference/facts/hw/audio_output.md`, sections
/// `The syscalls`, `The driver functions` and `The hypercalls`.
pub const AUDIO_PATH: &[AudioPathRow] = &[
    // sys_rsxaudio_initialize.
    syscall(650, 0x8000_0000_000E_C7A0),
    // sys_rsxaudio_finalize.
    syscall(651, 0x8000_0000_000E_CA3C),
    // sys_rsxaudio_import_shared_memory.
    syscall(652, 0x8000_0000_000E_C914),
    // sys_rsxaudio_unimport_shared_memory.
    syscall(653, 0x8000_0000_000E_C3D0),
    // sys_rsxaudio_create_connection.
    syscall(654, 0x8000_0000_000E_CCE0),
    // sys_rsxaudio_close_connection.
    syscall(655, 0x8000_0000_000E_CC10),
    // sys_rsxaudio_prepare_process.
    syscall(656, 0x8000_0000_000E_CB40),
    // sys_rsxaudio_start_process.
    syscall(657, 0x8000_0000_000E_C5A4),
    // sys_rsxaudio_stop_process.
    syscall(658, 0x8000_0000_000E_C4D4),
    // sys_rsxaudio_get_dma_param.
    syscall(659, 0x8000_0000_000E_C67C),
    // The open.
    function(0x8000_0000_0011_9F34),
    // The close.
    function(0x8000_0000_0011_9E48),
    // The import.
    function(0x8000_0000_0011_9DE8),
    // The set-up of the device's DMA base.
    function(0x8000_0000_0011_9568),
    // The interrupt set-up.
    function(0x8000_0000_0011_9604),
    // The interrupt removal.
    function(0x8000_0000_0011_9520),
    // The start of processing.
    function(0x8000_0000_0011_970C),
    // The stop.
    function(0x8000_0000_0011_946C),
    // The kick of a port's next block.
    function(0x8000_0000_0011_9384),
    // The interrupt handler.
    function(0x8000_0000_0011_9980),
    // The start's store of [`START_INTERRUPT_ENABLE`].
    register(INTR_EN_0, 0x8000_0000_0011_973C),
    // The stop's store of 0.
    register(INTR_EN_0, 0x8000_0000_0011_9498),
    // The handler's load of the channel status, and its store of the
    // same value, which clears the status bits.
    register(INTR_0, 0x8000_0000_0011_99C4),
    register(INTR_0, 0x8000_0000_0011_99CC),
    // The handler's load and clearing store of the output status.
    register(AX_IS, 0x8000_0000_0011_99C0),
    register(AX_IS, 0x8000_0000_0011_99C8),
    // The kick's wait on the channel's busy bit, and its stores.
    register(dmac(0, DMAC_KICK), 0x8000_0000_0011_9408),
    register(dmac(0, DMAC_SOURCE), 0x8000_0000_0011_9420),
    register(dmac(0, DMAC_DEST), 0x8000_0000_0011_9424),
    register(dmac(0, DMAC_DMASIZE), 0x8000_0000_0011_9428),
    register(dmac(0, DMAC_KICK), 0x8000_0000_0011_9434),
    // The handler's load of the kick register of channel 0.
    register(dmac(0, DMAC_KICK), 0x8000_0000_0011_9A18),
    // The handler's loads of AX_AOBP and AX_ISBP.
    register(AX_AOBP, 0x8000_0000_0011_9A1C),
    register(AX_ISBP, 0x8000_0000_0011_9A48),
    // The mute: a load and a store of the mute control.
    register(AX_MCTRL, 0x8000_0000_0011_9174),
    register(AX_MCTRL, 0x8000_0000_0011_9184),
    // The stop's three-wire load and store, and its loads of the control
    // of each S/PDIF output.
    register(AO_3WMCTRL, 0x8000_0000_0011_9224),
    register(AO_3WMCTRL, 0x8000_0000_0011_9234),
    register(ao_spd(0, AO_SPDCTRL), 0x8000_0000_0011_9238),
    register(ao_spd(0, AO_SPDCTRL), 0x8000_0000_0011_924C),
    // The stores of the first channel-status word of each S/PDIF output.
    register(ao_spd(0, AO_SPDCS), 0x8000_0000_0011_9138),
    register(ao_spd(0, AO_SPDCS), 0x8000_0000_0011_90EC),
    // gpu_device_map of page 1 by the open.
    hypercall(212, 0x8000_0000_0011_9FAC),
    // gpu_device_unmap of page 1 by the close.
    hypercall(213, 0x8000_0000_0011_9EB4),
    // allocate_io_segment: I/O space 0, 0x20000 bytes and pages of 4 KB.
    hypercall(116, 0x8000_0000_0007_D14C),
    // release_io_segment.
    hypercall(117, 0x8000_0000_0007_CE34),
    // put_iopte, by the import.
    hypercall(15, 0x8000_0000_0007_D3AC),
    // gpu_attribute 0x100, 7.
    hypercall(228, 0x8000_0000_0011_95C4),
    // connect_irq_plug_ext, by the interrupt set-up.
    hypercall(
        crate::lv1::call::CONNECT_IRQ_PLUG_EXT,
        0x8000_0000_0000_87F8,
    ),
    // disconnect_irq_plug_ext, by the interrupt removal.
    hypercall(
        crate::lv1::call::DISCONNECT_IRQ_PLUG_EXT,
        0x8000_0000_0000_915C,
    ),
    // The I/O segment of the open. The device reads each block from it.
    read(AudioStep::Dma),
    // sys_uart_receive and sys_uart_send.
    syscall(368, 0x8000_0000_0001_80DC),
    syscall(369, 0x8000_0000_0001_7F24),
    // read_virtual_uart and write_virtual_uart, by those syscalls.
    hypercall(crate::lv1::call::READ_VIRTUAL_UART, 0x8000_0000_0001_5FBC),
    hypercall(crate::lv1::call::WRITE_VIRTUAL_UART, 0x8000_0000_0001_6030),
];

#[cfg(test)]
#[path = "tests/audio_output_tests.rs"]
mod tests;
