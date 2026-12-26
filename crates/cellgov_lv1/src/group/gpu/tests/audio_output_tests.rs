use cellgov_mem::{ByteRange, GuestAddr, MemError, StagedWrite, StagingMemory};
use cellgov_ps3_abi::hw::audio_output::{ao_spd, AO_3WMCTRL, AO_SPDCTRL, AX_MCTRL, INTR_EN_0};
use cellgov_ps3_abi::hw::audio_output::{AUDIO_PORTS, START_INTERRUPT_ENABLE};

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
fn the_device_takes_the_start_and_no_later_load_gets_the_state_of_a_kicked_channel() {
    const STOP_WAIT: u64 = 0x8000_0000_0011_94C8;
    let mut mem = Machine::at_gpu_open().mem;
    for channel in 0..DMAC_CHANNELS {
        assert_eq!(load(&mem, dmac(channel, DMAC_KICK), STOP_WAIT), Some(0));
    }
    start(&mut mem);
    let kicked = [1, 2, 4, 5, 7, 8];
    for channel in 0..DMAC_CHANNELS {
        let state = load(&mem, dmac(channel, DMAC_KICK), STOP_WAIT);
        let expected = (!kicked.contains(&channel)).then_some(0);
        assert_eq!(state, expected, "channel {channel}");
        let known = word(&mem, dmac(channel, DMAC_KICK)).known;
        // A kick leaves the request and the status unknown.
        let fields = if kicked.contains(&channel) {
            KICK_EVENT
        } else {
            KICK_FIELDS
        };
        assert_eq!(known, fields, "channel {channel}");
    }
    assert_eq!(word(&mem, INTR_EN_0).value, START_INTERRUPT_ENABLE);
}

#[test]
fn the_loads_of_the_driver_s_mute_and_stop_get_what_lv1_left() {
    let mem = Machine::at_gpu_open().mem;
    // Each row: the register, the driver's loads and the word.
    let rows: [(u64, &[u64], u32); 4] = [
        (AX_MCTRL, &[0x9174, 0x91A8], 0x3F),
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
fn a_store_that_starts_an_output_or_raises_an_interrupt_is_refused() {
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
    let rows: [(&[Store], Store, bool); 24] = [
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
        (&enabled, (CHANNEL_1, 1), false),
        // The channel is not idle, and another channel is.
        (&kicked, (CHANNEL_1, 1), false),
        (&kicked, source, false),
        (&kicked, dest, false),
        (&kicked, size, false),
        (&kicked, (dmac(2, DMAC_SOURCE), 2), true),
        (&kicked, (INTR_EN_0, 1 << 2), false),
        (&kicked, (INTR_EN_0, 0), true),
        // A bit that is no field of the interrupt enable.
        (&[], (INTR_EN_0, 2), false),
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
