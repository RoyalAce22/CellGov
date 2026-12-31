use cellgov_mem::{ByteRange, GuestAddr, MemError, StagedWrite, StagingMemory};
use cellgov_ps3_abi::hw::audio_output::{ao_spd, AO_3WMCTRL, AO_SPDCTRL, AX_MCTRL, INTR_EN_0};
use cellgov_ps3_abi::hw::audio_output::{AUDIO_PORTS, START_INTERRUPT_ENABLE};
use cellgov_ps3_abi::hw::audio_register::KICK_STATUS;

#[path = "audio_interrupt_tests.rs"]
mod interrupt;

use super::super::storage::tests::Machine;
use super::*;

/// The effective address of an instruction that is no declared reader.
const OTHER: u64 = 0x8000_0000_0011_973C;

const SPDIF_1_CONTROL: u64 = ao_spd(1, AO_SPDCTRL);

/// Stores `value` at `register` as an instruction of the driver does, and
/// gives whether the device takes the store.
fn store(mem: &mut GuestMemory, register: u64, value: u32) -> bool {
    let real = AUDIO_REGISTER_BASE + register;
    if !mem.register_store_accepted(real, value, OTHER) {
        return false;
    }
    let range = ByteRange::new(GuestAddr::new(real), 4).expect("a word");
    let mut staging = StagingMemory::new();
    staging.stage(StagedWrite::new(range, &value.to_be_bytes()));
    staging.drain_into(mem).expect("the accepted store");
    true
}

/// The word that the driver's load at `reader` gets from `register`.
fn load(mem: &GuestMemory, register: u64, reader: u64) -> Option<u32> {
    let (_, bytes) = mem.register_read(AUDIO_REGISTER_BASE + register, reader)?;
    Some(u32::from_be_bytes(bytes.try_into().expect("a word")))
}

fn word(mem: &GuestMemory, register: u64) -> RegisterWord {
    mem.register_word(AUDIO_REGISTER_BASE + register)
        .expect("a register word")
}

/// Programs channel `channel` with a source at the bus address `source` in
/// system memory and a destination in the buffer of an output.
fn program(mem: &mut GuestMemory, channel: u64, source: u32) {
    assert!(store(mem, dmac(channel, DMAC_SOURCE), source | 2));
    assert!(store(mem, dmac(channel, DMAC_DEST), 0x1001));
    assert!(store(mem, dmac(channel, DMAC_DMASIZE), 31));
}

/// The stores of the driver's start with every port in use
/// [OFW-4.93 lv2_kernel a:0x800000000011972C-0x80000000001197E0].
fn start(mem: &mut GuestMemory) {
    assert!(store(mem, INTR_EN_0, START_INTERRUPT_ENABLE));
    let channels = || {
        AUDIO_PORTS.iter().flat_map(|port| {
            port.start_channels
                .map(|channel| (channel, port.start_dest, port.start_dmasize))
        })
    };
    for (channel, dest, size) in channels() {
        assert!(store(mem, dmac(channel, DMAC_SOURCE), 0x3001_8002));
        assert!(store(mem, dmac(channel, DMAC_DEST), dest));
        assert!(store(mem, dmac(channel, DMAC_DMASIZE), size));
    }
    for (channel, ..) in channels() {
        assert!(store(mem, dmac(channel, DMAC_KICK), 1), "channel {channel}");
    }
}

#[test]
fn the_transfers_of_a_start_end_after_their_time_and_the_driver_can_start_again() {
    const STOP_WAIT: u64 = 0x8000_0000_0011_94C8;
    const KICKED: [u64; 6] = [1, 2, 4, 5, 7, 8];
    // Each row: the tick at which the driver starts. An ended transfer keeps
    // nothing of its time, so each row ends with one hash.
    let hashes = [0, 0xFFFF_FFFF].map(|tick| {
        let mut mem = Machine::at_gpu_open().mem;
        mem.set_register_tick(RegisterTick(tick));
        let end = RegisterTick(tick + TRANSFER_TICKS);
        // Round 1 is the driver's second start, with no stop before it.
        for round in 0..2 {
            assert_eq!(mem.next_register_action(), None);
            start(&mut mem);
            assert_eq!(mem.next_register_action(), Some(end));
            mem.end_register_actions(RegisterTick(end.0 - 1));
            for channel in 0..DMAC_CHANNELS {
                let busy = KICKED.contains(&channel);
                let kick = word(&mem, dmac(channel, DMAC_KICK));
                let state = load(&mem, dmac(channel, DMAC_KICK), STOP_WAIT);
                assert_eq!(state, Some(u32::from(busy)), "channel {channel}");
                // No source gives the progress of a transfer.
                let unknown = if busy { KICK_STATUS } else { 0 };
                assert_eq!(kick.known, KICK_FIELDS & !unknown, "channel {channel}");
            }
            let ended_before = if round == 0 { 0 } else { interrupts(&KICKED) };
            assert_eq!(word(&mem, INTR_0).value, ended_before);
            mem.end_register_actions(end);
            for channel in 0..DMAC_CHANNELS {
                assert_eq!(word(&mem, dmac(channel, DMAC_KICK)), IDLE_KICK);
            }
            assert_eq!(word(&mem, INTR_0).value, interrupts(&KICKED));
        }
        assert_eq!(word(&mem, INTR_EN_0).value, START_INTERRUPT_ENABLE);
        mem.content_hash()
    });
    assert_eq!(hashes[0], hashes[1]);
}

/// The bit of each channel of `channels` in the two interrupt registers.
///
/// - Linux `sound/ppc/snd_ps3_reg.h`, `PS3_AUDIO_INTR_0_CHAN`: bit 2n of
///   channel n.
fn interrupts(channels: &[u64]) -> u32 {
    channels.iter().map(|channel| 1 << (2 * channel)).sum()
}

fn line(mem: &GuestMemory) -> Line {
    let lines = mem.register_lines();
    let line = lines.iter().find(|line| line.0 == GPU_AUDIO_LINE_BASE);
    line.expect("the line of the audio device").1
}

#[test]
fn the_line_is_high_while_an_enabled_channel_has_its_status_set() {
    let mut mem = Machine::at_gpu_open().mem;
    let kicks = |mem: &mut GuestMemory| {
        for channel in [1, 3] {
            program(mem, channel, 0x3001_8000);
            assert!(store(mem, dmac(channel, DMAC_KICK), 1));
        }
        assert_eq!(line(mem), Line::Low);
        mem.end_register_actions(RegisterTick(TRANSFER_TICKS));
    };
    kicks(&mut mem);
    // Each row: a store, the status after it and the line.
    let rows = [
        ((INTR_EN_0, 1 << 4), 0x44, Line::Low),
        ((INTR_EN_0, 1 << 2), 0x44, Line::High),
        ((INTR_0, 1 << 6), 0x04, Line::High),
        ((INTR_0, 0), 0x04, Line::High),
        ((INTR_EN_0, 0), 0x04, Line::Low),
        ((INTR_EN_0, 1 << 2), 0x04, Line::High),
        ((INTR_0, u32::MAX), 0, Line::Low),
    ];
    for ((register, value), status, expected) in rows {
        assert!(store(&mut mem, register, value));
        assert_eq!(word(&mem, INTR_0).value, status, "{register:#x} {value:#x}");
        assert_eq!(line(&mem), expected, "{register:#x} {value:#x}");
    }
    kicks(&mut mem);
    assert_eq!(line(&mem), Line::High);
}

#[test]
fn a_store_that_enables_an_interrupt_ends_the_earlier_transfers_first() {
    // Each row: the time of the store after the kick of channel 1, the line
    // at once after it and the next end after it. If the transfer of channel 1
    // is not due at the store, the line rises at its end. Channel 0 starts one
    // tick after channel 1.
    let (first, second) = (TRANSFER_TICKS, TRANSFER_TICKS + 1);
    let rows = [
        (TRANSFER_TICKS - 1, Line::Low, Some(first)),
        (TRANSFER_TICKS, Line::High, Some(second)),
        (TRANSFER_TICKS + 1, Line::High, None),
    ];
    for (tick, expected, next) in rows {
        let mut mem = Machine::at_gpu_open().mem;
        program(&mut mem, 1, 0x3001_8000);
        assert!(store(&mut mem, dmac(1, DMAC_KICK), 1));
        mem.set_register_tick(RegisterTick(1));
        program(&mut mem, 0, 0x3001_8000);
        assert!(store(&mut mem, dmac(0, DMAC_KICK), 1));
        mem.set_register_tick(RegisterTick(tick));
        assert!(store(&mut mem, INTR_EN_0, 1 << 2));
        assert_eq!(line(&mem), expected, "tick {tick}");
        let next = next.map(RegisterTick);
        assert_eq!(mem.next_register_action(), next, "tick {tick}");
        mem.end_register_actions(RegisterTick(first));
        assert_eq!(line(&mem), Line::High, "tick {tick}");
        let left = (tick <= first).then_some(RegisterTick(second));
        assert_eq!(mem.next_register_action(), left, "tick {tick}");
    }
}

#[test]
fn a_store_to_the_mute_control_keeps_the_line_and_a_due_transfer() {
    let mut mem = Machine::at_gpu_open().mem;
    assert!(store(&mut mem, INTR_EN_0, 1 << 2));
    program(&mut mem, 1, 0x3001_8000);
    assert!(store(&mut mem, dmac(1, DMAC_KICK), 1));
    let end = RegisterTick(TRANSFER_TICKS);
    mem.set_register_tick(RegisterTick(TRANSFER_TICKS + 1));
    for (expected, next) in [(Line::Low, Some(end)), (Line::High, None)] {
        for value in [u32::MAX, 0] {
            assert!(store(&mut mem, AX_MCTRL, value));
            assert_eq!(line(&mem), expected, "{value:#x}");
            assert_eq!(mem.next_register_action(), next, "{value:#x}");
        }
        mem.end_register_actions(end);
    }
}

#[test]
fn the_loads_of_the_driver_s_mute_stop_and_interrupt_handler_get_what_lv1_left() {
    let mem = Machine::at_gpu_open().mem;
    // Each row: the register, the driver's loads and the word.
    let rows: [(u64, &[u64], u32); 6] = [
        (INTR_0, &[0x99C4], 0),
        (AX_MCTRL, &[0x9174, 0x91A8], 0x3F),
        (AX_IS, &[0x99C0], 0),
        (AO_3WMCTRL, &[0x9224, 0x9290], 0x40_0100),
        (ao_spd(0, AO_SPDCTRL), &[0x9238], 0x40_0800),
        (SPDIF_1_CONTROL, &[0x924C], 0x40_0800),
    ];
    for (register, readers, expected) in rows {
        for reader in readers {
            let reader = 0x8000_0000_0011_0000 + reader;
            assert_eq!(load(&mem, register, reader), Some(expected), "{reader:#x}");
        }
        assert_eq!(load(&mem, register, OTHER), None, "{register:#x}");
    }
}

#[test]
fn a_store_that_starts_an_output_or_changes_a_busy_channel_is_refused() {
    const CHANNEL_1: u64 = dmac(1, DMAC_KICK);
    // Each row: the stores before, and the store with whether the device
    // takes it.
    type Store = (u64, u32);
    let source = (dmac(1, DMAC_SOURCE), 0x3001_8002);
    let dest = (dmac(1, DMAC_DEST), 0x1001);
    let size = (dmac(1, DMAC_DMASIZE), 31);
    let programmed = [source, dest, size];
    let kicked = [source, dest, size, (CHANNEL_1, 1)];
    let enabled = [source, dest, size, (INTR_EN_0, 1 << 2)];
    let rows: [(&[Store], Store, bool); 25] = [
        // The kick needs a source, a destination and a size.
        (&programmed, (CHANNEL_1, 1), true),
        (&[], (CHANNEL_1, 1), false),
        (&[dest, size], (CHANNEL_1, 1), false),
        (&[source, size], (CHANNEL_1, 1), false),
        (&[source, dest], (CHANNEL_1, 1), false),
        (
            &[(source.0, 0x3001_8000), dest, size],
            (CHANNEL_1, 1),
            false,
        ),
        (&[source, (dest.0, 0x1000), size], (CHANNEL_1, 1), false),
        // No kick, and a kick that waits for an event.
        (&programmed, (CHANNEL_1, 0), false),
        (&programmed, (CHANNEL_1, 0x1_0001), false),
        // The interrupt of the channel is enabled.
        (&enabled, (CHANNEL_1, 1), true),
        // The channel is not idle, and another channel is.
        (&kicked, (CHANNEL_1, 1), false),
        (&kicked, source, false),
        (&kicked, dest, false),
        (&kicked, size, false),
        (&kicked, (dmac(2, DMAC_SOURCE), 2), true),
        (&kicked, (INTR_EN_0, 1 << 2), true),
        (&kicked, (INTR_EN_0, 0), true),
        // A bit that is no field of the interrupt enable.
        (&[], (INTR_EN_0, 2), false),
        // The interrupt handler stores the status of the outputs back.
        (&[], (AX_IS, 0), true),
        // The mute, and the stops of the outputs.
        (&[], (AX_MCTRL, 0), true),
        (&[], (AO_3WMCTRL, 0x40_0100), true),
        // The enable of an output, and another clock divider.
        (&[], (AO_3WMCTRL, 0x8040_0100), false),
        (&[], (AO_3WMCTRL, 0x20_0100), false),
        (&[], (ao_spd(0, AO_SPDCTRL), 0x8040_0800), false),
        (&[], (SPDIF_1_CONTROL, 0x8040_0800), false),
    ];
    for (row, (before, (register, value), taken)) in rows.into_iter().enumerate() {
        let mut mem = Machine::at_gpu_open().mem;
        for &(register, value) in before {
            assert!(store(&mut mem, register, value), "row {row}");
        }
        assert_eq!(store(&mut mem, register, value), taken, "row {row}");
    }
}

#[test]
fn a_store_that_the_device_takes_keeps_its_fields_only() {
    let mut mem = Machine::at_gpu_open().mem;
    program(&mut mem, 3, 0x3001_8000);
    assert!(store(&mut mem, AX_MCTRL, 0xFFFF_FFF0));
    let expected = RegisterWord {
        value: 0xE030,
        known: 0xE03F,
    };
    assert_eq!(word(&mem, AX_MCTRL), expected);
    let source = word(&mem, dmac(3, DMAC_SOURCE));
    assert_eq!(source, RegisterWord::known(0x3001_8002));
}

#[test]
fn a_second_declaration_of_the_device_is_refused() {
    let mut mem = Machine::at_gpu_open().mem;
    let refused = declare_audio_registers(&mut mem, "4.93");
    let real = AUDIO_REGISTER_BASE + INTR_EN_0;
    assert_eq!(refused, Err(MemError::RegisterWordRepeated { real }));
}
