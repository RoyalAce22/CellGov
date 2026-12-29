//! The registers of the audio device, which is a part of the GPU.
//!
//! The model covers the device while each output is stopped, as lv1 leaves
//! it for the partition. The AV manager starts an output for a command of
//! the partition, and CellGov answers no such command. So no output takes a
//! sample, and no interrupt of the device comes.
//!
//! CellGov models these registers as one register file:
//! - the interrupt enable of the DMA channels;
//! - the mute control;
//! - the control of the three-wire outputs and of each S/PDIF output;
//! - the kick, source, destination and size of each DMA channel.
//!
//! A reserved bit of a control register or of a kick register is never
//! known. The word of a source, a destination or a size holds each bit of
//! the last store, and no load gets it. Any other register of the device
//! lies in an unmodelled span.
//!
//! Facts: `topic:hw.audio_output.registers_at_start`,
//! `topic:hw.audio_output.register_fields`.

use cellgov_mem::{DmaView, GuestMemory, MemError, RegisterStore, RegisterWord};
use cellgov_ps3_abi::hw::audio_output::{
    channel_interrupt, dmac, DMAC_CHANNELS, DMAC_DEST, DMAC_DMASIZE, DMAC_KICK, DMAC_SOURCE,
};
use cellgov_ps3_abi::hw::audio_register::{
    AUDIO_REGISTERS_AT_START, AUDIO_REGISTER_READS, DMA_DEST_AUDIO_FIFO, DMA_SOURCE_SYSTEM_MEMORY,
    DMA_TARGET, INTERRUPT_CHANNELS, KICK_EVENT, KICK_FIELDS, KICK_REQUEST,
};
use cellgov_ps3_abi::lv1::gpu::AUDIO_REGISTER_BASE;

/// The index of each control register in the file, in the order of
/// [`AUDIO_REGISTERS_AT_START`].
const INTERRUPT_ENABLE: usize = 0;
const MUTE: usize = 1;
const THREE_WIRE: usize = 2;
const SPDIF_0: usize = 3;
const SPDIF_1: usize = 4;

/// The number of control registers, which come before the DMA channels.
const CONTROLS: usize = AUDIO_REGISTERS_AT_START.len();

/// The registers of one DMA channel, in the order of the file.
const CHANNEL_REGISTERS: [u64; 4] = [DMAC_KICK, DMAC_SOURCE, DMAC_DEST, DMAC_DMASIZE];

/// The index of each register in [`CHANNEL_REGISTERS`].
const KICK: usize = 0;
const SOURCE: usize = 1;
const DEST: usize = 2;
const DMASIZE: usize = 3;

/// The index in the file of register `register` of DMA channel `channel`.
const fn channel_word(channel: usize, register: usize) -> usize {
    CONTROLS + channel * CHANNEL_REGISTERS.len() + register
}

/// The registers of the file, each with its real address and its state when
/// the partition can first map the device.
fn registers() -> Vec<(u64, RegisterWord)> {
    let controls = AUDIO_REGISTERS_AT_START.iter().map(|start| {
        let word = RegisterWord {
            value: start.value,
            known: start.fields,
        };
        (AUDIO_REGISTER_BASE + start.register, word)
    });
    let channels = (0..DMAC_CHANNELS).flat_map(|channel| {
        CHANNEL_REGISTERS.map(|register| {
            let word = if register == DMAC_KICK {
                RegisterWord {
                    value: 0,
                    known: KICK_FIELDS,
                }
            } else {
                RegisterWord::UNKNOWN
            };
            (AUDIO_REGISTER_BASE + dmac(channel, register), word)
        })
    });
    controls.chain(channels).collect()
}

/// Declares the register file of the audio device in `mem`, with the loads
/// of the kernel's driver at `firmware`.
///
/// # Errors
///
/// Returns the refusal of `mem` for a register that no unmodelled span
/// holds, or that `mem` holds already.
pub(super) fn declare_audio_registers(
    mem: &mut GuestMemory,
    firmware: &str,
) -> Result<(), MemError> {
    mem.declare_registers(&registers(), store_register)?;
    let reads = AUDIO_REGISTER_READS
        .iter()
        .filter(|read| read.firmware == firmware);
    for read in reads {
        let channels = if read.register == dmac(0, DMAC_KICK) {
            DMAC_CHANNELS
        } else {
            1
        };
        for channel in 0..channels {
            let register = read.register + dmac(channel, 0) - dmac(0, 0);
            let real = AUDIO_REGISTER_BASE + register;
            mem.declare_register_reader(real, read.reader, read.kept, None)?;
        }
    }
    Ok(())
}

/// Whether the audio registers in `storage` hold each value that the AV
/// manager stores for `AUDIO_INIT`.
///
/// The AV manager runs its register set-up and its stop again for the
/// command. Of the registers that they store to, a store of the partition
/// can change only the mute control. They store to no register of a DMA
/// channel. The function returns `true` for a `storage` with no audio
/// registers.
///
/// Facts: `topic:hw.audio_output.registers_at_start`,
/// `lv1.uart.av_manager.audio_init`.
pub(crate) fn audio_init_changes_nothing(storage: &GuestMemory) -> bool {
    let start = AUDIO_REGISTERS_AT_START[MUTE];
    storage
        .register_word(AUDIO_REGISTER_BASE + start.register)
        .is_none_or(|word| word.value == start.value)
}

/// The rule of the register file.
///
/// The rule accepts these stores:
/// - a store to the interrupt enable that enables the interrupt of idle
///   channels only;
/// - a store to the mute control. A stopped output plays nothing, so the
///   store has no other effect;
/// - a store of the held value to the control of an output. Another store
///   can start the output or change its clock;
/// - a store to a register of an idle channel. A kick must also pass
///   [`kick`].
///
/// A channel is idle until a store kicks it. No source gives the time of
/// the transfer, so no later store of the partition makes it idle again.
fn store_register(
    words: &mut [RegisterWord],
    index: usize,
    store: RegisterStore,
    _dma: DmaView<'_>,
) -> bool {
    let value = store.value;
    match index {
        INTERRUPT_ENABLE => {
            let idle = (0..DMAC_CHANNELS as usize)
                .filter(|&channel| is_idle(words, channel))
                .fold(0, |bits, channel| bits | channel_interrupt(channel as u64));
            words[index].value = value;
            value & !idle == 0
        }
        MUTE => {
            words[index].value = value & words[index].known;
            true
        }
        THREE_WIRE | SPDIF_0 | SPDIF_1 => value == words[index].value,
        _ => {
            let at = index - CONTROLS;
            let channel = at / CHANNEL_REGISTERS.len();
            if !is_idle(words, channel) {
                return false;
            }
            if at % CHANNEL_REGISTERS.len() == KICK {
                return kick(words, channel, value);
            }
            words[index] = RegisterWord::known(value);
            true
        }
    }
}

/// Whether no store kicked DMA channel `channel`.
fn is_idle(words: &[RegisterWord], channel: usize) -> bool {
    let word = words[channel_word(channel, KICK)];
    word.known & !word.value & KICK_REQUEST != 0
}

/// Kicks the idle channel `channel` with a store of `value`, and gives
/// whether the model takes the kick.
///
/// The transfer moves samples from system memory to the buffer of an
/// output, so its end changes no byte that the partition can read. It ends
/// at a time that no source gives. After the kick, the request and the
/// status of the channel are not known.
///
/// The model takes only a kick that has all of these properties:
/// - its value is [`KICK_REQUEST`] alone, so it waits for no event;
/// - the source and the destination name the memories of such a transfer,
///   and a store gave the size;
/// - the channel's interrupt is disabled. Otherwise the end of the transfer
///   raises an interrupt.
fn kick(words: &mut [RegisterWord], channel: usize, value: u32) -> bool {
    let target = |register: usize| {
        let word = words[channel_word(channel, register)];
        (word.known & DMA_TARGET == DMA_TARGET).then_some(word.value & DMA_TARGET)
    };
    let programmed = target(SOURCE) == Some(DMA_SOURCE_SYSTEM_MEMORY)
        && target(DEST) == Some(DMA_DEST_AUDIO_FIFO)
        && target(DMASIZE).is_some();
    let interrupt = words[INTERRUPT_ENABLE].value & channel_interrupt(channel as u64);
    if value != KICK_REQUEST || !programmed || interrupt != 0 {
        return false;
    }
    words[channel_word(channel, KICK)] = RegisterWord {
        value: 0,
        known: KICK_EVENT,
    };
    true
}

/// Each bit of the interrupt enable that a store can set is a field of it.
const _: () = assert!(AUDIO_REGISTERS_AT_START[INTERRUPT_ENABLE].fields == INTERRUPT_CHANNELS);

#[cfg(test)]
#[path = "tests/audio_output_tests.rs"]
mod tests;
