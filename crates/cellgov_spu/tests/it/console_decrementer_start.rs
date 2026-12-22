//! The decrementer and the Tm event that an SPU thread starts with, as the
//! `spu_decrementer_start` capture shows them.
//!
//! The probe ran five groups of six threads one after another. The threads
//! of a group take all six SPEs of the process, so each later thread
//! follows a thread of the group before it on its SPE.

// [CBEA p:139 s:9.7] the SPU decrementer starts when a wrch instruction targets SPU_WrDec.

use cellgov_core::Runtime;
use cellgov_exec::UnitStatus;
use cellgov_mem::GuestMemory;
use cellgov_ps3_abi::hw::spu::{
    event, SPU_RD_DEC, SPU_RD_EVENT_MASK, SPU_RD_EVENT_STAT, SPU_WR_DEC, SPU_WR_EVENT_ACK,
    SPU_WR_EVENT_MASK,
};
use cellgov_spu::SpuExecutionUnit;
use cellgov_time::Budget;

use crate::asm::{ai, il, rchcnt, rdch, wrch};

const PROBE: &str = "spu_decrementer_start";

const GROUPS: usize = 5;
const THREADS: usize = 6;

/// The payload's last word but one when every group ran.
const DONE: u32 = 0x4445_4353;

/// The count that group 1 leaves running and group 2 leaves stopped.
const ODD_COUNT: u32 = 0x1234_5678;

/// What one thread read, in record order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Record {
    at_entry: u32,
    again: u32,
    mask: u32,
    tm_count: u32,
    tm_status: u32,
    after_spin: u32,
    /// The Tm count and status after a written count of 1 passed zero.
    control: [u32; 2],
}

/// Each group's records, and the time bases before its start and after its
/// join.
fn console() -> [([Record; THREADS], [u64; 2]); GROUPS] {
    let path = cellgov_micro_suite::required_capture!(PROBE, "observation.json");
    let observation = cellgov_compare::baseline::load(&path)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let p = &observation.memory_regions[0].data;
    assert_eq!(p.len(), 1056);
    let word = |at: usize| u32::from_be_bytes(p[at..at + 4].try_into().expect("4 bytes"));
    let time = |at: usize| u64::from(word(at)) << 32 | u64::from(word(at + 4));
    assert_eq!((word(1040), word(1048)), (0, DONE), "every step ran");
    std::array::from_fn(|g| {
        let records = std::array::from_fn(|t| {
            let at = 32 * (THREADS * g + t);
            Record {
                at_entry: word(at),
                again: word(at + 4),
                mask: word(at + 8),
                tm_count: word(at + 12),
                tm_status: word(at + 16),
                after_spin: word(at + 20),
                control: [word(at + 24), word(at + 28)],
            }
        });
        (records, [time(960 + 16 * g), time(968 + 16 * g)])
    })
}

/// Runs the probe's reads on a new SPU of CellGov.
fn cellgov() -> Record {
    let spin = |count: u32| {
        [
            il(20, count),
            ai(20, 20, 0x3FF),
            // `brnz $20, -1`: back to the `ai`.
            0x2100_0000 | 0xFFFF << 7 | 20,
        ]
    };
    let mut program = vec![
        rdch(3, SPU_RD_DEC),
        rdch(4, SPU_RD_DEC),
        rdch(5, SPU_RD_EVENT_MASK),
        il(10, event::TM),
        wrch(SPU_WR_EVENT_MASK, 10),
        rchcnt(6, SPU_RD_EVENT_STAT),
    ];
    program.extend(spin(0x1000));
    program.extend([
        rdch(7, SPU_RD_DEC),
        il(11, 0),
        il(12, 0xFFFF),
        wrch(SPU_WR_EVENT_MASK, 11),
        wrch(SPU_WR_EVENT_ACK, 12),
        il(13, 1),
        wrch(SPU_WR_DEC, 13),
    ]);
    program.extend(spin(0x1000));
    program.extend([
        wrch(SPU_WR_EVENT_MASK, 10),
        rchcnt(8, SPU_RD_EVENT_STAT),
        rdch(9, SPU_RD_EVENT_STAT),
        0,
    ]);
    let mut rt = Runtime::new(GuestMemory::new(0x1000), Budget::new(256), 400);
    let unit = rt.register_unit_with(|id| {
        let mut spu = SpuExecutionUnit::new(id);
        let ls = &mut spu.state_mut().ls;
        for (i, word) in program.iter().enumerate() {
            ls[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
        }
        spu
    });
    for _ in 0..400 {
        if rt.registry().effective_status(unit) == Some(UnitStatus::Finished) {
            break;
        }
        let Ok(mut step) = rt.step() else { break };
        rt.commit_step(&mut step).expect("the step commits");
    }
    assert_eq!(
        rt.registry().effective_status(unit),
        Some(UnitStatus::Finished),
        "the SPU ran to its stop"
    );
    let state = rt
        .registry()
        .get(unit)
        .and_then(|unit| unit.as_any().downcast_ref::<SpuExecutionUnit>())
        .expect("the SPU unit")
        .state();
    let reg = |r: u8| state.reg_word(r);
    Record {
        at_entry: reg(3),
        again: reg(4),
        mask: reg(5),
        tm_count: reg(6),
        tm_status: 0,
        after_spin: reg(7),
        control: [reg(8), reg(9)],
    }
}

#[test]
fn a_new_threads_decrementer_is_stopped_with_no_tm_pending_as_on_the_console() {
    let console = console().into_iter().flat_map(|(records, _)| records);
    for (who, r) in std::iter::once(("CellGov", cellgov())).chain(console.map(|r| ("console", r))) {
        assert_eq!(
            r,
            Record {
                at_entry: r.at_entry,
                again: r.at_entry,
                mask: 0,
                tm_count: 0,
                tm_status: 0,
                after_spin: r.at_entry,
                control: [1, event::TM],
            },
            "{who}"
        );
    }
}

#[test]
fn a_new_thread_on_the_console_holds_the_count_left_on_its_spe_and_cellgov_does_not() {
    let groups = console();
    // The count each group reads ran down from this value in the group
    // before it: a written 1, the odd count, the odd count stopped at
    // once, and a written 1.
    let left = [1, ODD_COUNT, ODD_COUNT, 1];
    for (g, left) in (1..GROUPS).zip(left) {
        let ran = groups[g]
            .0
            .map(|r| u64::from(left.wrapping_sub(r.at_entry)));
        let bound = if g == 3 {
            1
        } else {
            groups[g].1[1] - groups[g - 1].1[0]
        };
        assert!(
            ran.iter().all(|&ran| ran <= bound),
            "group {g}: the counts ran {ran:?} ticks from {left:#x}, more than {bound}"
        );
        assert!(
            groups[g].0.iter().all(|r| r.at_entry != u32::MAX),
            "group {g}"
        );
    }
    // CellGov does not model which SPE a thread runs on.
    assert_eq!(cellgov().at_entry, u32::MAX);
}
