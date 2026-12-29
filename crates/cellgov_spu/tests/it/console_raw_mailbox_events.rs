//! CellGov's SPU raises the Le and Me events of the
//! `spu_raw_mailbox_events` probe where the reference console does:
//!
//! - A new SPU starts with Le pending, and with Me and A clear.
//! - Each event rises when the PPU reads its full outbound mailbox. The
//!   read is a Raw SPU call, or a load of the area of a physical SPU.
//!
//! The words come from the probe's console capture.

use cellgov_core::Runtime;
use cellgov_effects::Effect;
use cellgov_event::UnitId;
use cellgov_exec::UnitStatus;
use cellgov_mem::GuestMemory;
use cellgov_ps3_abi::hw::spu::event;
use cellgov_spu::SpuExecutionUnit;
use cellgov_time::Budget;

use crate::spu_area::{
    self, commit, doubleword, range, word, AREA, CHANNEL, DATA, OUT_INTR_MBOX, OUT_MBOX, PROBLEM,
};
use crate::support::{run_to_stop, spu};

/// `tests/micro/spu/spu_raw_mailbox_events/spu/main.S` as the SPU assembler
/// encodes it (`spu-objdump` of the built image), block by block.
const BLOCKS: [(usize, &[u32]); 3] = [
    (
        0x000,
        &[
            0x01a0_0583,
            0x2084_0003,
            0x4084_0005,
            0x21a0_0085,
            0x01e0_0003,
            0x2084_0203,
            0x4080_6005,
            0x21a0_0085,
            0x01e0_0003,
            0x2084_0403,
            0x4080_0004,
            0x2000_0183,
            0x01a0_0004,
            0x21a0_0104,
            0x2084_0604,
            0x40ff_ff86,
            0x21a0_0106,
            0x4108_8887,
            0x6088_8887,
            0x21a0_0e07,
            0x01e0_0003,
            0x2084_0803,
            0x0000_2001,
        ],
    ),
    (
        0x100,
        &[
            0x01e0_0003,
            0x2084_0a03,
            0x4080_0004,
            0x2000_0183,
            0x01a0_0004,
            0x21a0_0104,
            0x2084_0c04,
            0x4111_1107,
            0x6091_1107,
            0x21a0_0f07,
            0x01e0_0003,
            0x2084_0e03,
            0x0000_2002,
        ],
    ),
    (
        0x200,
        &[
            0x01e0_0003,
            0x2084_1003,
            0x4080_0004,
            0x2000_0183,
            0x01a0_0004,
            0x21a0_0104,
            0x2084_1204,
            0x4084_0005,
            0x21a0_0085,
            0x01e0_0003,
            0x2084_1403,
            0x0000_2003,
        ],
    ),
];

/// Where the program stores its words: the preferred slot of the
/// quadword at `WORDS_LS + 16 k`.
const WORDS_LS: usize = 0x2000;
const SPU_WORDS: usize = 11;

const PROBE: &str = "spu_raw_mailbox_events";

/// The capture as big-endian words.
fn console_words() -> Vec<u32> {
    let path = cellgov_micro_suite::required_capture!(PROBE, "observation.json");
    let observation = cellgov_compare::baseline::load(&path)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let p = &observation.memory_regions[0].data;
    assert_eq!(p.len(), 96);
    let words: Vec<u32> = p
        .as_chunks::<4>()
        .0
        .iter()
        .map(|b| u32::from_be_bytes(*b))
        .collect();
    assert_eq!((words[0], words[1]), (0, 0), "the probe ran every step");
    words
}

#[test]
fn the_probe_raises_the_consoles_mailbox_events() {
    let console_words = console_words();
    let mut rt = Runtime::new(GuestMemory::new(0x1000), Budget::new(100), 100);
    let unit = rt.register_unit_with(|id| {
        let mut spu = SpuExecutionUnit::new(id);
        let state = spu.state_mut();
        for (base, words) in BLOCKS {
            for (i, word) in words.iter().enumerate() {
                state.ls[base + i * 4..base + i * 4 + 4].copy_from_slice(&word.to_be_bytes());
            }
        }
        // A raw SPU's interrupt mailbox has a reader: the PPU's
        // sys_raw_spu_read_puint_mb.
        state.channels.out_intr_mbox_connected = true;
        spu
    });

    run_to_stop(&mut rt, unit, 20);
    assert_eq!(rt.read_unit_out_mbox(unit), Ok(Some(console_words[7])));
    rt.write_unit_npc(unit, 0x100).expect("the SPU is stopped");
    rt.restart_unit(unit).expect("the SPU restarts");
    run_to_stop(&mut rt, unit, 20);
    assert_eq!(rt.read_unit_out_intr_mbox(unit), Ok(Some(console_words[9])));
    rt.write_unit_npc(unit, 0x200).expect("the SPU is stopped");
    rt.restart_unit(unit).expect("the SPU restarts");
    run_to_stop(&mut rt, unit, 20);
    assert_stored_words(&rt, unit, &console_words);
}

#[test]
fn loads_of_an_area_raise_the_consoles_mailbox_events() {
    let console_words = console_words();
    let program = BLOCKS.iter().flat_map(|&(base, insns)| {
        let at = (AREA + base as u64..).step_by(4);
        at.zip(insns).map(|(at, &insn)| word(at, insn))
    });
    let mut effects: Vec<Effect> = program.collect();
    // The kernel reads a message of its own program before it starts this
    // one, so Le is pending.
    // Facts: `hw.spu.area_start.program_message`, `hw.spu.area_start.message_read`.
    effects.extend([doubleword(CHANNEL, 0), doubleword(DATA, event::LE.into())]);
    let program_stores = effects.len();
    let accessor = UnitId::new(0);
    let loads = [Some((OUT_MBOX, 4)), Some((OUT_INTR_MBOX, 8)), None];
    for ((entry, _), load) in BLOCKS.into_iter().zip(loads) {
        let (npc, run_cntl) = (PROBLEM + 0x4034, PROBLEM + 0x401C);
        effects.extend([word(npc, entry as u32), word(run_cntl, 1)]);
        effects.extend(load.map(|(at, len)| Effect::SharedReadIntent {
            range: range(at, len),
            source: accessor,
        }));
    }
    let (mut rt, unit) = spu_area::runtime(effects);
    commit(&mut rt, program_stores);
    for (status, load) in console_words[4..7].iter().zip(loads) {
        commit(&mut rt, 2);
        rt.set_unit_status_override(accessor, UnitStatus::Blocked);
        run_to_stop(&mut rt, unit, 30);
        rt.clear_unit_status_override(accessor);
        let shown = rt.memory().read(range(PROBLEM + 0x4024, 4));
        assert_eq!(shown.expect("SPU_Status")[..], status.to_be_bytes());
        commit(&mut rt, usize::from(load.is_some()));
    }
    assert_stored_words(&rt, unit, &console_words);
}

/// Asserts that `unit` stored the words that the console's SPU stored.
#[track_caller]
fn assert_stored_words(rt: &Runtime, unit: UnitId, console_words: &[u32]) {
    let ls = &spu(rt, unit).state().ls;
    let cellgov: Vec<u32> = (0..SPU_WORDS)
        .map(|k| {
            let at = WORDS_LS + 16 * k;
            u32::from_be_bytes(ls[at..at + 4].try_into().expect("4 bytes"))
        })
        .collect();
    assert_eq!(
        cellgov,
        console_words[11..11 + SPU_WORDS],
        "(mask, A count, Le|Me count, status, count full, count after the read, \
         status, count full, count after the read, status, A count)"
    );
}
