//! The census of the 4.93 kernel's audio path: the syscalls, kernel
//! functions, audio registers, hypercalls and DMA from a title's
//! `sys_rsxaudio` calls down to the audio device behind lv1.
//!
//! Each row of [`AUDIO_PATH`] names one step and the evidence that
//! settles it ([`Evidence`]). The path has these layers, from the top:
//! - The firmware's `sys/external/liblv2.sprx` is the only module that
//!   calls the syscalls 650 to 659 (LV2 caller census,
//!   `docs/reference/lv2/tables/caller.tsv`).
//! - The syscall handlers call one driver in the kernel. Only the
//!   driver's functions access the device or make a device hypercall.
//! - The driver maps two pages of the GPU's devices with
//!   `gpu_device_map`. Page 1 holds the device's interrupt outlet at
//!   offset 0. Page 2 holds the audio registers ([`AUDIO_REGISTERS`]).
//!   Linux `sound/ppc/snd_ps3.c`, `snd_ps3_allocate_irq` and
//!   `snd_ps3_driver_probe`, map the same two pages.
//! - The device reads the samples by DMA through one I/O segment. The
//!   driver maps the title's shared memory into that segment with
//!   `put_iopte`.
//!
//! The device takes one block of samples for each kick of a DMA channel.
//! A completed block raises the device interrupt. The driver's interrupt
//! handler then passes the port number to the kernel and kicks the
//! port's next block ([`AUDIO_PORTS`]).
//!
//! The boot of the 4.93 kernel stops before any title runs, so no row is
//! run-observed. The kernel's AV manager requests reach lv1 through the
//! virtual UART syscalls (368 and 369), and the census lists only them.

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
/// The start of processing programs the two start channels of a port and
/// kicks them when the first word of the port's kernel object is not 0
/// [OFW-4.93 lv2_kernel a:0x8000000000119740-0x80000000001197E0]. The
/// census does not give the meaning of that word.
///
/// The interrupt handler tests one bit of [`INTR_0`] for each port. On that
/// bit it passes the port number to the kernel and kicks the port's next
/// block.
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
/// The rows are in the order of the layers of the module documentation.
pub const AUDIO_PATH: &[AudioPathRow] = &[
    // sys_rsxaudio_initialize opens the device
    // [OFW-4.93 lv2_kernel a:0x80000000000EC850] and closes it again on a
    // failure [OFW-4.93 lv2_kernel a:0x80000000000EC888].
    syscall(650, 0x8000_0000_000E_C7A0),
    // sys_rsxaudio_finalize closes the device
    // [OFW-4.93 lv2_kernel a:0x80000000000ECAE4].
    syscall(651, 0x8000_0000_000E_CA3C),
    // sys_rsxaudio_import_shared_memory maps the shared memory into the
    // I/O segment [OFW-4.93 lv2_kernel a:0x80000000000EC9D4].
    syscall(652, 0x8000_0000_000E_C914),
    // sys_rsxaudio_unimport_shared_memory checks that the device is open
    // [OFW-4.93 lv2_kernel a:0x80000000000ED5E0].
    syscall(653, 0x8000_0000_000E_C3D0),
    // sys_rsxaudio_create_connection copies the IDs of the three ports'
    // kernel objects in and accesses no device
    // [OFW-4.93 lv2_kernel a:0x80000000000ECD88-0x80000000000ECE10].
    syscall(654, 0x8000_0000_000E_CCE0),
    // sys_rsxaudio_close_connection removes the device interrupt
    // [OFW-4.93 lv2_kernel a:0x80000000000ECCA0].
    syscall(655, 0x8000_0000_000E_CC10),
    // sys_rsxaudio_prepare_process sets up the device interrupt
    // [OFW-4.93 lv2_kernel a:0x80000000000ECBD0].
    syscall(656, 0x8000_0000_000E_CB40),
    // sys_rsxaudio_start_process starts the DMA channels
    // [OFW-4.93 lv2_kernel a:0x80000000000EC63C].
    syscall(657, 0x8000_0000_000E_C5A4),
    // sys_rsxaudio_stop_process mutes the outputs and stops the DMA
    // channels [OFW-4.93 lv2_kernel a:0x80000000000EC564].
    syscall(658, 0x8000_0000_000E_C4D4),
    // sys_rsxaudio_get_dma_param returns one of two values that the open
    // saved, by its second argument (0 or 1), and accesses no device
    // [OFW-4.93 lv2_kernel a:0x80000000000ECF20-0x80000000000ECF54].
    syscall(659, 0x8000_0000_000E_C67C),
    // The open. It maps page 1 and page 2
    // [OFW-4.93 lv2_kernel a:0x8000000000119FA4-0x8000000000119FAC]
    // [OFW-4.93 lv2_kernel a:0x8000000000119FF4-0x8000000000119FFC],
    // allocates an I/O segment of 0x20000 bytes
    // [OFW-4.93 lv2_kernel a:0x800000000011A108-0x800000000011A118], and
    // keeps the doubleword at offset 0 of page 1 as the interrupt outlet
    // [OFW-4.93 lv2_kernel a:0x800000000011A140-0x800000000011A154].
    function(0x8000_0000_0011_9F34),
    // The close. It releases the I/O segment
    // [OFW-4.93 lv2_kernel a:0x8000000000119EF0] and unmaps page 2 and
    // page 1 [OFW-4.93 lv2_kernel a:0x8000000000119F18-0x8000000000119F20]
    // [OFW-4.93 lv2_kernel a:0x8000000000119EAC-0x8000000000119EB4].
    function(0x8000_0000_0011_9E48),
    // The import. It maps the pages of the shared memory into the I/O
    // segment [OFW-4.93 lv2_kernel a:0x8000000000119E18-0x8000000000119E20].
    function(0x8000_0000_0011_9DE8),
    // The set-up of the device's DMA base. Linux `sound/ppc/snd_ps3.c`,
    // `snd_ps3_audio_set_base_addr`, makes the same `gpu_attribute` call
    // with 0x100 and 7.
    function(0x8000_0000_0011_9568),
    // The interrupt set-up. It connects the outlet
    // [OFW-4.93 lv2_kernel a:0x8000000000119670].
    function(0x8000_0000_0011_9604),
    // The interrupt removal. It disconnects the outlet
    // [OFW-4.93 lv2_kernel a:0x8000000000119540].
    function(0x8000_0000_0011_9520),
    // The start: see [`AUDIO_PORTS`].
    function(0x8000_0000_0011_970C),
    // The stop. It clears the interrupt enable and waits for each of the
    // ten channels to go idle
    // [OFW-4.93 lv2_kernel a:0x80000000001194A0-0x80000000001194E8].
    function(0x8000_0000_0011_946C),
    // The kick of a port's next block. It polls the channel's busy bit at
    // most 1001 times, with a delay after each busy poll
    // [OFW-4.93 lv2_kernel a:0x80000000001193EC-0x8000000000119414], and
    // then writes the source, the destination, the size and the kick,
    // also when the channel stays busy
    // [OFW-4.93 lv2_kernel a:0x8000000000119464-0x8000000000119468].
    function(0x8000_0000_0011_9384),
    // The interrupt handler. It loops until no bit of [`AX_IS`] or
    // [`INTR_0`] that it handles is set
    // [OFW-4.93 lv2_kernel a:0x80000000001199D4-0x80000000001199F4].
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
    // gpu_device_map of page 1 by the open. The open maps page 2 at
    // [OFW-4.93 lv2_kernel a:0x8000000000119FFC].
    hypercall(212, 0x8000_0000_0011_9FAC),
    // gpu_device_unmap of page 1 by the close.
    hypercall(213, 0x8000_0000_0011_9EB4),
    // allocate_io_segment: I/O space 0, 0x20000 bytes and pages of 4 KB.
    // - The open passes the size and the flag of pages of 4 KB
    //   [OFW-4.93 lv2_kernel a:0x800000000011A108-0x800000000011A118].
    // - The flag selects page shift 12
    //   [OFW-4.93 lv2_kernel a:0x800000000007D188-0x800000000007D1A4].
    // - The call sets I/O space 0
    //   [OFW-4.93 lv2_kernel a:0x800000000007D13C-0x800000000007D148].
    hypercall(116, 0x8000_0000_0007_D14C),
    // release_io_segment.
    hypercall(117, 0x8000_0000_0007_CE34),
    // put_iopte, by the import.
    hypercall(15, 0x8000_0000_0007_D3AC),
    // gpu_attribute 0x100, 7
    // [OFW-4.93 lv2_kernel a:0x8000000000119578-0x8000000000119584].
    hypercall(228, 0x8000_0000_0011_95C4),
    // connect_irq_plug_ext, by the interrupt set-up through the function
    // at [OFW-4.93 lv2_kernel a:0x8000000000013E1C], whose call at
    // [OFW-4.93 lv2_kernel a:0x8000000000013E48] reaches the `sc`.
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
    // sys_uart_receive and sys_uart_send. Linux `drivers/ps3/ps3av.c`,
    // `ps3av_vuart_write`, sends the audio mode to the AV manager over a
    // virtual UART port.
    syscall(368, 0x8000_0000_0001_80DC),
    syscall(369, 0x8000_0000_0001_7F24),
    // read_virtual_uart and write_virtual_uart, by those syscalls.
    hypercall(crate::lv1::call::READ_VIRTUAL_UART, 0x8000_0000_0001_5FBC),
    hypercall(crate::lv1::call::WRITE_VIRTUAL_UART, 0x8000_0000_0001_6030),
];

#[cfg(test)]
#[path = "tests/audio_output_tests.rs"]
mod tests;
