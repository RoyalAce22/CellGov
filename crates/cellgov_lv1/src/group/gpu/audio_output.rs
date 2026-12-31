//! The registers of the audio device, which is a part of the GPU.
//!
//! The model covers the device while each output is stopped, as lv1 leaves
//! it for the partition. The AV manager starts an output only after the
//! partition's command `AUDIO_MODE`, which CellGov refuses. So no output
//! takes a sample, and no output gives an interrupt.
//!
//! A DMA channel moves samples to the buffer of an output also while the
//! output is stopped. The end of a transfer sets the interrupt status of its
//! channel. The request line of the device is high while an enabled channel
//! has its status set.
//!
//! No source says what a transfer to a full buffer does. CellGov ends it as
//! any other transfer. The kernel's driver can start twice with no stop
//! between, and its second start stores to the channels without a wait.
//!
//! CellGov models these registers as one register file:
//! - the interrupt status and the interrupt enable of the DMA channels;
//! - the interrupt status of the outputs;
//! - the mute control;
//! - the control of the three-wire outputs and of each S/PDIF output;
//! - the kick, source, destination and size of each DMA channel.
//!
//! The record words hold the time at which the transfer of each busy channel
//! ends.
//!
//! A reserved bit of a control register or of a kick register is never
//! known. The word of a source, a destination or a size holds each bit of
//! the last store, and no load gets it. Any other register of the device
//! lies in an unmodelled span.
//!
//! Facts: `topic:hw.audio_output.registers_at_start`,
//! `topic:hw.audio_output.register_fields`.

use cellgov_mem::{
    DmaView, GuestMemory, Line, MemError, RegisterStore, RegisterTick, RegisterTimer, RegisterWord,
};
use cellgov_ps3_abi::hw::audio_output::{
    channel_interrupt, dmac, AX_IS, DMAC_CHANNELS, DMAC_DEST, DMAC_DMASIZE, DMAC_KICK, DMAC_SOURCE,
    INTR_0,
};
use cellgov_ps3_abi::hw::audio_register::{
    AUDIO_REGISTERS_AT_START, AUDIO_REGISTER_READS, DMA_DEST_AUDIO_FIFO, DMA_SOURCE_SYSTEM_MEMORY,
    DMA_TARGET, INTERRUPT_CHANNELS, KICK_EVENT, KICK_FIELDS, KICK_REQUEST,
};
use cellgov_ps3_abi::lv1::gpu::AUDIO_REGISTER_BASE;
use cellgov_time::TICKS_PER_USEC;

use super::GpuState;
use crate::device_line::GPU_AUDIO_LINE_BASE;

/// The irq outlet that lv1 signals for an interrupt of the audio device, or
/// `None` before the GPU open. The open constructs it as its first outlet.
///
/// Facts: `hw.audio_output.interrupt.outlet`, `lv1.gpu.open_outlets.1`,
/// `lv1.gpu.open_outlets.2`.
pub(crate) fn audio_outlet(state: &GpuState) -> Option<u64> {
    state.open_outlets().map(|[audio, _]| audio)
}

/// The guest ticks from a kick to the end of its transfer.
///
/// CellGov chose 1 microsecond for each size, because no source gives the
/// time.
const TRANSFER_TICKS: u64 = TICKS_PER_USEC;

/// The index of each control register in the file, in the order of
/// [`AUDIO_REGISTERS_AT_START`].
const INTERRUPT_ENABLE: usize = 0;
const MUTE: usize = 1;
const THREE_WIRE: usize = 2;
const SPDIF_0: usize = 3;
const SPDIF_1: usize = 4;
const CHANNEL_STATUS: usize = 5;
const OUTPUT_STATUS: usize = 6;

/// The number of control registers, which come before the DMA channels.
const CONTROLS: usize = AUDIO_REGISTERS_AT_START.len();

/// The registers of one DMA channel, in the order of the file.
const CHANNEL_REGISTERS: [u64; 4] = [DMAC_KICK, DMAC_SOURCE, DMAC_DEST, DMAC_DMASIZE];

/// The index of each register in [`CHANNEL_REGISTERS`].
const KICK: usize = 0;
const SOURCE: usize = 1;
const DEST: usize = 2;
const DMASIZE: usize = 3;

/// The kick register of an idle channel.
const IDLE_KICK: RegisterWord = RegisterWord {
    value: 0,
    known: KICK_FIELDS,
};

/// The index in the file of register `register` of DMA channel `channel`.
const fn channel_word(channel: usize, register: usize) -> usize {
    CONTROLS + channel * CHANNEL_REGISTERS.len() + register
}

/// The number of DMA channels.
const CHANNELS: usize = DMAC_CHANNELS as usize;

/// The number of record words: the high and the low word of the time at which
/// the transfer of each channel ends.
const RECORD: usize = 2 * CHANNELS;

/// The index in the file of the first record word of DMA channel `channel`.
const fn end_word(channel: usize) -> usize {
    channel_word(CHANNELS, 0) + 2 * channel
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
                IDLE_KICK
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
    mem.declare_registers_with_line(&registers(), RECORD, store_register, None, request_line)?;
    let timer = RegisterTimer {
        next: next_end,
        end: end_transfers,
    };
    mem.declare_register_timer(GPU_AUDIO_LINE_BASE, timer)?;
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

/// The rule of the register file.
///
/// The rule accepts these stores:
/// - a store to an interrupt status. Each 1 clears its bit;
/// - a store to the interrupt enable that sets fields only;
/// - a store to the mute control, by the partition or by the AV manager for
///   a command. A stopped output plays nothing, so the store has no other
///   effect;
/// - a store of the held value to the control of an output. Another store
///   can start the output or change its clock;
/// - a store to a register of an idle channel. A kick must also pass
///   [`kick`]. Linux writes the registers of a channel only while the channel
///   is idle, and no source gives what a store to a busy channel does.
///
/// The stores of a step land at the end of the step, before the end of a
/// transfer that was due earlier in the step. CellGov chose that order: the
/// transfer then ends as if it took until the end of the step, and no source
/// gives its time. A store to the interrupt enable is the exception, because
/// the runtime gives an interrupt the time of its transfer's end. Without it,
/// an interrupt that such a store enables would come before the store.
fn store_register(
    words: &mut [RegisterWord],
    index: usize,
    store: RegisterStore,
    dma: DmaView<'_>,
) -> bool {
    let value = store.value;
    match index {
        CHANNEL_STATUS | OUTPUT_STATUS => {
            words[index].value &= !value;
            true
        }
        INTERRUPT_ENABLE => {
            end_transfers(words, dma.tick());
            words[index].value = value;
            value & !INTERRUPT_CHANNELS == 0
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
                return kick(words, channel, value, dma.tick());
            }
            words[index] = RegisterWord::known(value);
            true
        }
    }
}

/// Whether DMA channel `channel` runs no transfer.
fn is_idle(words: &[RegisterWord], channel: usize) -> bool {
    words[channel_word(channel, KICK)].value & KICK_REQUEST == 0
}

/// The time at which the transfer of DMA channel `channel` ends, or `None`
/// for an idle channel.
fn end_of(words: &[RegisterWord], channel: usize) -> Option<RegisterTick> {
    let at = end_word(channel);
    let half = |word: RegisterWord| u64::from(word.value);
    let end = half(words[at]) << 32 | half(words[at + 1]);
    (!is_idle(words, channel)).then_some(RegisterTick(end))
}

/// The time at which the next transfer ends, or `None` while each channel is
/// idle.
fn next_end(words: &[RegisterWord]) -> Option<RegisterTick> {
    (0..CHANNELS)
        .filter_map(|channel| end_of(words, channel))
        .min()
}

/// Ends each transfer that is due at `tick`: the channel is idle again, and
/// its interrupt status is set.
///
/// The transfer moved samples to the buffer of an output, so no byte that the
/// partition can read changes.
fn end_transfers(words: &mut [RegisterWord], tick: RegisterTick) {
    for channel in 0..CHANNELS {
        if end_of(words, channel).is_none_or(|end| end > tick) {
            continue;
        }
        words[channel_word(channel, KICK)] = IDLE_KICK;
        words[end_word(channel)] = RegisterWord::UNKNOWN;
        words[end_word(channel) + 1] = RegisterWord::UNKNOWN;
        words[CHANNEL_STATUS].value |= channel_interrupt(channel as u64);
    }
}

/// The request line of the audio device to lv1.
///
/// The line is the OR of each status bit whose enable bit is set. Linux
/// `sound/ppc/snd_ps3_reg.h` gives this rule for `PS3_AUDIO_INTR_EN_0`.
///
/// An output also raises the line, but only a running one does.
fn request_line(words: &[RegisterWord]) -> Line {
    let raised = words[CHANNEL_STATUS].value & words[INTERRUPT_ENABLE].value;
    if raised == 0 {
        Line::Low
    } else {
        Line::High
    }
}

/// Kicks the idle channel `channel` with a store of `value` at `tick`, and
/// gives whether the model takes the kick.
///
/// While the transfer runs, the request of the channel is 1, and no source
/// gives its progress.
///
/// The model takes only a kick that has all of these properties:
/// - its value is [`KICK_REQUEST`] alone, so it waits for no event;
/// - the source and the destination name the memories of such a transfer,
///   and a store gave the size.
fn kick(words: &mut [RegisterWord], channel: usize, value: u32, tick: RegisterTick) -> bool {
    let target = |register: usize| {
        let word = words[channel_word(channel, register)];
        (word.known & DMA_TARGET == DMA_TARGET).then_some(word.value & DMA_TARGET)
    };
    let programmed = target(SOURCE) == Some(DMA_SOURCE_SYSTEM_MEMORY)
        && target(DEST) == Some(DMA_DEST_AUDIO_FIFO)
        && target(DMASIZE).is_some();
    if value != KICK_REQUEST || !programmed {
        return false;
    }
    words[channel_word(channel, KICK)] = RegisterWord {
        value: KICK_REQUEST,
        known: KICK_REQUEST | KICK_EVENT,
    };
    let end = tick.0.saturating_add(TRANSFER_TICKS);
    words[end_word(channel)] = RegisterWord::known((end >> 32) as u32);
    words[end_word(channel) + 1] = RegisterWord::known(end as u32);
    true
}

/// Each bit of the interrupt enable that a store can set is a field of it.
const _: () = assert!(AUDIO_REGISTERS_AT_START[INTERRUPT_ENABLE].fields == INTERRUPT_CHANNELS);

const _: () = assert!(
    AUDIO_REGISTERS_AT_START[CHANNEL_STATUS].register == INTR_0
        && AUDIO_REGISTERS_AT_START[OUTPUT_STATUS].register == AX_IS,
    "the rule clears the bits of the two status registers"
);

#[cfg(test)]
#[path = "tests/audio_output_tests.rs"]
mod tests;
