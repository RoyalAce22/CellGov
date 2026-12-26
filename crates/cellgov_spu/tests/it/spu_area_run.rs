//! What the area of an SPU shows after another unit starts the SPU with
//! `SPU_RunCntl`: its waits, its outbound mailbox and the halt of its
//! decrementer.

#![allow(
    clippy::unwrap_used,
    reason = "integration test: a panic on unexpected failure is the right behavior"
)]

use cellgov_core::{Runtime, SpuAreaRefusal};
use cellgov_effects::Effect;
use cellgov_event::UnitId;
use cellgov_exec::UnitStatus;
use cellgov_ps3_abi::hw::spu::{
    event::TM, SPU_RD_EVENT_STAT, SPU_STATUS_P, SPU_STATUS_R, SPU_STATUS_W, SPU_WR_DEC,
    SPU_WR_EVENT_MASK, SPU_WR_OUT_MBOX,
};

use crate::asm::{rdch, wrch};
use crate::spu_area::{commit, doubleword, range, runtime_with, word, AREA, PROBLEM};
use crate::support::loaded_spu;

/// The unit that emits the stores and the loads.
const ACCESSOR: UnitId = UnitId::new(0);

const RUN_CNTL: u64 = PROBLEM + 0x401C;
const STATUS: u64 = PROBLEM + 0x4024;
const MBOX_STAT: u64 = PROBLEM + 0x4014;
const MFC_CNTL: u64 = AREA + 0x6_3000;

/// Dh of `MFC_CNTL` [CBEA p:228 s:15.10].
const DH: u64 = 1 << 35;

/// The count in r3 and the event mask in r4.
const REGISTERS: [(u8, u32); 2] = [(3, 50), (4, TM)];

fn load(at: u64) -> Effect {
    Effect::SharedReadIntent {
        range: range(at, 4),
        source: ACCESSOR,
    }
}

/// A runtime that commits the stores of `program`, `before` and a start,
/// and then steps the SPU alone until it waits or stops. The accessor then
/// emits `after`.
fn started(program: &[u32], before: Vec<Effect>, after: Vec<Effect>) -> (Runtime, UnitId) {
    let addresses = (AREA..).step_by(4);
    let mut effects: Vec<Effect> = addresses
        .zip(program)
        .map(|(at, &insn)| word(at, insn))
        .collect();
    effects.extend(before);
    effects.push(word(RUN_CNTL, 1));
    let count = effects.len();
    effects.extend(after);
    let (mut rt, spu) = runtime_with(effects, |id| loaded_spu(id, &[], &REGISTERS));
    // The SPU cannot run before its start, so each step is the accessor's.
    commit(&mut rt, count);
    rt.set_unit_status_override(ACCESSOR, UnitStatus::Blocked);
    for _ in 0..50 {
        if rt.registry().effective_status(spu) != Some(UnitStatus::Runnable) {
            rt.clear_unit_status_override(ACCESSOR);
            return (rt, spu);
        }
        let mut step = rt.step().unwrap();
        rt.commit_step(&mut step).unwrap();
    }
    panic!("the SPU still runs");
}

/// The word of `SPU_Status` that the window shows.
fn status(rt: &Runtime) -> u32 {
    let bytes = rt.memory().read(range(STATUS, 4)).unwrap();
    u32::from_be_bytes(bytes[..].try_into().unwrap())
}

/// The refusal of the accessor's next access.
fn next_refusal(rt: &mut Runtime) -> Option<SpuAreaRefusal> {
    let step = rt.step().unwrap();
    rt.refused_spu_area_access(&step).map(|r| r.refusal)
}

/// [CBEA p:94 s:8.5.2] W is 1 only while the SPU waits on a blocked channel.
#[test]
fn a_wait_shows_in_the_status_until_the_decrementer_ends_it() {
    let program = [
        wrch(SPU_WR_EVENT_MASK, 4),
        wrch(SPU_WR_DEC, 3),
        rdch(5, SPU_RD_EVENT_STAT),
        0,
    ];
    let (mut rt, spu) = started(&program, vec![], vec![]);
    assert_eq!(status(&rt), SPU_STATUS_R | SPU_STATUS_W);
    // No unit can run, so the next step first fires the deadline.
    let mut step = rt.step().unwrap();
    assert_eq!(status(&rt), SPU_STATUS_R);
    rt.commit_step(&mut step).unwrap();
    let mut step = rt.step().unwrap();
    rt.commit_step(&mut step).unwrap();
    assert_eq!(status(&rt), SPU_STATUS_P);
    assert_eq!(crate::spu_area::state(&rt, spu).reg_word(5), TM);
}

#[test]
fn a_load_after_the_spu_ran_is_refused_when_the_model_lacks_a_word_of_it() {
    // The program, the stores before the start, the load and its refusal.
    let cases = [
        // The outbound mailbox holds a message, whose count the model does
        // not give.
        (
            vec![wrch(SPU_WR_OUT_MBOX, 3), 0],
            vec![],
            MBOX_STAT,
            Some(SpuAreaRefusal::UnknownBits(0xFF)),
        ),
        (vec![0], vec![], MBOX_STAT, None),
        // The decrementer is halted, and then it is not.
        (
            vec![wrch(SPU_WR_DEC, 3), 0],
            vec![doubleword(MFC_CNTL, DH)],
            STATUS,
            Some(SpuAreaRefusal::SpuFaulted),
        ),
        (
            vec![wrch(SPU_WR_DEC, 3), 0],
            vec![doubleword(MFC_CNTL, DH), doubleword(MFC_CNTL, 0)],
            STATUS,
            None,
        ),
        // A stop with no code leaves the code of the status unknown.
        // `heqi r0, r1, 0` halts [SPU-ISA p:151 s:7].
        (
            vec![0x7F << 24 | 1 << 7],
            vec![],
            STATUS,
            Some(SpuAreaRefusal::UnknownBits(0xFFFF_0000)),
        ),
    ];
    for (row, (program, before, at, refusal)) in cases.into_iter().enumerate() {
        let (mut rt, _) = started(&program, before, vec![load(at)]);
        assert_eq!(next_refusal(&mut rt), refusal, "row {row}");
    }
}
