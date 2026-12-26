//! The data address breakpoint match of each load and store.

use std::collections::BTreeSet;

use crate::exec::test_support::uid;
use crate::exec::{execute, ExecuteVerdict, PpuFault, PpuInterrupt};
use crate::instruction::fuzz::generation_descriptors;
use crate::instruction::PpuInstruction as I;
use crate::state::PpuState;
use crate::store_buffer::StoreBuffer;
use crate::supervisor::{DataBreakpoint, SupervisorState};
use cellgov_effects::Effect;
use cellgov_ps3_abi::hw::ppu_supervisor::{MSR_DR, MSR_FP, MSR_HV, MSR_PR, MSR_SF, MSR_VXU};
use cellgov_ps3_abi::lv1::dabr::{
    DABRX_BTI, DABRX_HYP, DABRX_PNH, DABRX_PRO, DABR_BT, DABR_DR, DABR_DW,
};
use cellgov_sync::ReservedLine;

/// A translating problem-state thread with both units available.
const PROBLEM: u64 = MSR_SF | MSR_FP | MSR_VXU | MSR_PR | MSR_DR;

const BOTH: u64 = DABR_BT | DABR_DW | DABR_DR;

/// The bytes at 0 that each case can access.
const MEMORY: usize = 0x2000;

fn thread(msr: u64, dabr: u64, dabrx: u64) -> PpuState {
    let mut state = PpuState::new();
    let mut registers = SupervisorState::new(msr);
    registers.breakpoint = DataBreakpoint { dabr, dabrx };
    state.set_supervisor(Some(registers));
    state
}

/// Runs `insn` on `state`. Returns its verdict, each doubleword that it
/// read or staged a store to, and whether it staged a store.
fn run(insn: &I, state: &mut PpuState) -> (ExecuteVerdict, BTreeSet<u64>, bool) {
    let mem = vec![0u8; MEMORY];
    let views = [cellgov_mem::RegionView::plain(0, &mem)];
    let mut effects = Vec::new();
    let mut stores = StoreBuffer::new();
    let verdict = execute(insn, state, uid(), &views, &mut effects, &mut stores);
    let reads = effects.iter().filter_map(|e| match e {
        Effect::SharedReadIntent { range, .. } => Some((range.start().raw(), range.length())),
        _ => None,
    });
    let writes = stores.snapshot();
    let wrote = !writes.is_empty();
    let writes = writes.iter().map(|s| (s.addr, u64::from(s.len)));
    let touched = reads
        .chain(writes)
        .flat_map(|(at, len)| (at..at + len).map(|byte| byte & !7))
        .collect();
    (verdict, touched, wrote)
}

fn matched(ea: u64, store: bool) -> ExecuteVerdict {
    ExecuteVerdict::Fault(PpuFault::Interrupt(PpuInterrupt::DataBreakpoint {
        ea,
        store,
    }))
}

/// [PPC-Book3 p:40 s:4.7] A load or store matches when any byte that it accesses is in the breakpoint's doubleword; a cache management instruction other than dcbz never matches.
#[test]
fn every_load_and_store_stops_at_a_breakpoint_on_each_doubleword_that_it_accesses() {
    let (mut loads, mut stores, mut stops) = (0, 0, 0);
    for descriptor in generation_descriptors() {
        let Ok(insn) = crate::decode::decode(descriptor.canonical_word) else {
            continue;
        };
        // An indexed form adds two of the seeds.
        for seed in [0x400, 0x404, 0x409, 0x40E, 0x41C] {
            let start = |dabr| {
                let mut state = thread(PROBLEM, dabr, DABRX_PRO);
                state.set_gpr_all([seed; 32]);
                state.set_xer(9);
                state.set_reservation(Some(ReservedLine::containing(2 * seed)));
                state
            };
            let (verdict, touched, wrote) = run(&insn, &mut start(0));
            if verdict != ExecuteVerdict::Continue {
                continue;
            }
            let near = touched.iter().flat_map(|d| [d.wrapping_sub(8), *d, d + 8]);
            for doubleword in near.collect::<BTreeSet<u64>>() {
                let case = format!("{insn:?} seed {seed:#x} breakpoint {doubleword:#x}");
                let mut state = start(doubleword | BOTH);
                let hash = state.state_hash();
                let (verdict, done, _) = run(&insn, &mut state);
                if !touched.contains(&doubleword) {
                    assert_eq!(verdict, ExecuteVerdict::Continue, "{case}");
                    continue;
                }
                match verdict {
                    ExecuteVerdict::Fault(PpuFault::Interrupt(PpuInterrupt::DataBreakpoint {
                        store,
                        ..
                    })) => {
                        assert_eq!(store, wrote, "{case}");
                        *(if store { &mut stores } else { &mut loads }) += 1;
                    }
                    ExecuteVerdict::Fault(PpuFault::Unmodelled(_)) => stops += 1,
                    other => panic!("{case}: {other:?}"),
                }
                assert!(done.is_empty(), "{case}: {done:x?}");
                assert_eq!(state.state_hash(), hash, "{case}");
            }
        }
    }
    assert!(loads > 100, "only {loads} loads matched");
    assert!(stores > 100, "only {stores} stores matched");
    assert!(stops > 10, "only {stops} matches stopped as unmodelled");
}

#[test]
fn a_match_needs_the_access_kind_the_privilege_and_the_translation_that_the_registers_name() {
    const LOAD: I = I::Lwz {
        rt: 3,
        ra: 4,
        imm: 0,
    };
    const STORE: I = I::Stw {
        rs: 3,
        ra: 4,
        imm: 0,
    };
    const AT: u64 = 0x1000;
    let base = MSR_SF | MSR_DR;
    let (kernel, hypervisor, problem) = (base, base | MSR_HV, base | MSR_PR);
    let real = MSR_SF | MSR_PR;
    // [PPC-Book3 p:40 s:4.7] The DW and DR bits, the BT and BTI bits and the three PRIVM bits select the accesses that can match, and a data access in real addressing mode never matches.
    let cases = [
        (LOAD, problem, DABR_BT | DABR_DR, DABRX_PRO, true),
        (LOAD, problem, DABR_BT | DABR_DW, DABRX_PRO, false),
        (STORE, problem, DABR_BT | DABR_DW, DABRX_PRO, true),
        (STORE, problem, DABR_BT | DABR_DR, DABRX_PRO, false),
        (LOAD, problem, DABR_BT, DABRX_PRO, false),
        (LOAD, problem, BOTH, 0, false),
        (LOAD, problem, BOTH, DABRX_PNH | DABRX_HYP, false),
        (LOAD, kernel, BOTH, DABRX_PNH, true),
        (LOAD, kernel, BOTH, DABRX_PRO | DABRX_HYP, false),
        (LOAD, hypervisor, BOTH, DABRX_HYP, true),
        (LOAD, hypervisor, BOTH, DABRX_PRO | DABRX_PNH, false),
        // Hypervisor state needs MSR[PR] = 0.
        (LOAD, problem | MSR_HV, BOTH, DABRX_PRO, true),
        (LOAD, problem, DABR_DR, DABRX_PRO, false),
        (LOAD, problem, DABR_DR, DABRX_PRO | DABRX_BTI, true),
        (LOAD, real, BOTH, DABRX_PRO, false),
        (LOAD, real, DABR_DR, DABRX_PRO, false),
        (LOAD, real, DABR_DR, DABRX_PRO | DABRX_BTI, false),
    ];
    for (insn, msr, bits, dabrx, matches) in cases {
        let mut state = thread(msr, AT | bits, dabrx);
        state.set_gpr(4, AT);
        let (verdict, ..) = run(&insn, &mut state);
        let want = if matches {
            matched(AT, insn == STORE)
        } else {
            ExecuteVerdict::Continue
        };
        assert_eq!(
            verdict, want,
            "{insn:?} msr {msr:#x} bits {bits:#x} dabrx {dabrx:#x}"
        );
    }
}

/// A case: the instruction, r4, XER, the breakpoint's doubleword and the
/// verdict. r5 is 0.
type Case = (I, u64, u64, u64, ExecuteVerdict);

#[test]
fn the_access_decides_between_a_match_a_stop_and_no_match() {
    const UNDEFINED: &str =
        "a data address breakpoint on a dcbz or a zero-length string, where a match is undefined";
    const PAST_FIRST: &str =
        "a data address breakpoint past the first doubleword of a microcoded load or store";
    const BESIDE: &str = "a data address breakpoint beside the element of a vector element load";
    let stop = |what| ExecuteVerdict::Fault(PpuFault::Unmodelled(what));
    let illegal = |name| ExecuteVerdict::Fault(PpuFault::illegal(name));
    let runs = ExecuteVerdict::Continue;
    let lmw = |rt, ra| I::Lmw { rt, ra, imm: 0 };
    let ld = I::Ld {
        rt: 3,
        ra: 4,
        imm: 0,
    };
    let std = I::Std {
        rs: 3,
        ra: 4,
        imm: 0,
    };
    let lfd = I::Lfd {
        frt: 3,
        ra: 4,
        imm: 0,
    };
    let lha = I::Lha {
        rt: 3,
        ra: 4,
        imm: 0,
    };
    let lswx = I::Lswx {
        rt: 6,
        ra: 4,
        rb: 5,
    };
    let stswx = I::Stswx {
        rs: 6,
        ra: 4,
        rb: 5,
    };
    let lvebx = I::Lvebx {
        vt: 3,
        ra: 4,
        rb: 5,
    };
    let stvebx = I::Stvebx {
        vs: 3,
        ra: 4,
        rb: 5,
    };
    let lvx = I::Lvx {
        vt: 3,
        ra: 4,
        rb: 5,
    };
    let lvrx = I::Lvrx {
        vt: 3,
        ra: 4,
        rb: 5,
    };
    let stwcx = I::Stwcx {
        rs: 3,
        ra: 4,
        rb: 5,
    };
    let lwarx = I::Lwarx {
        rt: 3,
        ra: 4,
        rb: 5,
    };
    let lwzu = I::Lwzu {
        rt: 4,
        ra: 4,
        imm: 0,
    };
    let dcbz = I::Dcbz { ra: 4, rb: 5 };
    let dcbst = I::Dcbst { ra: 4, rb: 5 };
    let cases: Vec<Case> = vec![
        // [CBE-Handbook p:250 s:9.5.3.1] A nonmicrocoded access alters no storage at a match, so a match in its second doubleword interrupts too.
        (ld, 0x1004, 0, 0x1000, matched(0x1004, false)),
        (ld, 0x1004, 0, 0x1008, matched(0x1004, false)),
        (ld, 0x1004, 0, 0x1010, runs.clone()),
        (ld, 0x100C, 0, 0x1010, matched(0x100C, false)),
        (std, 0x1004, 0, 0x1008, matched(0x1004, true)),
        // [CBE-Handbook p:730 s:A.1.3.2] A fixed-point access across a 32-byte boundary, and a word-aligned floating-point doubleword, run as microcode.
        (std, 0x101C, 0, 0x1018, matched(0x101C, true)),
        (std, 0x101C, 0, 0x1020, stop(PAST_FIRST)),
        // [PPC-Book1 p:15 s:1.12.2] An effective address wraps from 2^64 - 1 to 0, so this operand ends in the doubleword at 0.
        (std, 0xFFFF_FFFF_FFFF_FFFC, 0, 0, stop(PAST_FIRST)),
        (lfd, 0x1004, 0, 0x1000, matched(0x1004, false)),
        (lfd, 0x1004, 0, 0x1008, stop(PAST_FIRST)),
        // [CBE-Handbook p:290 s:9.10] The breakpoint comes ahead of the alignment interrupt.
        (lfd, 0x1002, 0, 0x1008, matched(0x1002, false)),
        (lwarx, 0x1002, 0, 0x1000, matched(0x1002, false)),
        // [CBE-Handbook p:729 s:A.1 Table A-4] A load algebraic runs as microcode, by byte.
        (lha, 0x1007, 0, 0x1000, matched(0x1007, false)),
        (lha, 0x1007, 0, 0x1008, stop(PAST_FIRST)),
        // [CBE-Handbook p:250 s:9.5.3.1] An stwcx. matches with no reservation.
        (stwcx, 0x1000, 0, 0x1000, matched(0x1000, true)),
        (lmw(28, 4), 0x1000, 0, 0x1000, matched(0x1000, false)),
        (lmw(28, 4), 0x1000, 0, 0x1008, stop(PAST_FIRST)),
        (lmw(28, 4), 0x1000, 0, 0x1010, runs.clone()),
        // [CBE-Handbook p:254 s:9.5.9] An invalid lmw makes only the loads ahead of RA.
        (lmw(2, 4), 0x1000, 0, 0x1000, matched(0x1000, false)),
        (lmw(2, 4), 0x1000, 0, 0x1008, illegal("lmw")),
        (lmw(4, 4), 0x1000, 0, 0x1000, illegal("lmw")),
        (lwzu, 0x1000, 0, 0x1000, illegal("lwzu")),
        // [PPC-Book3 p:40 s:4.7] Whether a match occurs is undefined for a load or store string of zero length and for dcbz.
        (lswx, 0x1000, 8, 0x1000, matched(0x1000, false)),
        (lswx, 0x1000, 0, 0x1000, stop(UNDEFINED)),
        (lswx, 0x1000, 0, 0x1008, runs.clone()),
        (stswx, 0x1000, 0, 0x1000, stop(UNDEFINED)),
        (dcbz, 0x1040, 0, 0x1000, stop(UNDEFINED)),
        (dcbz, 0x1040, 0, 0x1078, stop(UNDEFINED)),
        (dcbz, 0x1040, 0, 0x1080, runs.clone()),
        // [PPC-Book3 p:40 s:4.7] The cache management instructions other than dcbz never match.
        (dcbst, 0x1000, 0, 0x1000, runs.clone()),
        (lvebx, 0x1009, 0, 0x1008, matched(0x1009, false)),
        (lvebx, 0x1009, 0, 0x1000, stop(BESIDE)),
        (stvebx, 0x1009, 0, 0x1000, runs.clone()),
        (lvx, 0x1009, 0, 0x1000, matched(0x1000, false)),
        (lvrx, 0x1009, 0, 0x1000, matched(0x1009, false)),
        // [CBE-Handbook p:744 s:A.3.3 Table A-9] A quadword-aligned lvrx makes no access.
        (lvrx, 0x1000, 0, 0x1000, runs),
    ];
    for (insn, r4, xer, doubleword, want) in cases {
        let mut state = thread(PROBLEM, doubleword | BOTH, DABRX_PRO);
        state.set_gpr(4, r4);
        state.set_xer(xer);
        let (verdict, ..) = run(&insn, &mut state);
        assert_eq!(
            verdict, want,
            "{insn:?} r4 {r4:#x} xer {xer} breakpoint {doubleword:#x}"
        );
    }
}

/// [CBE-Handbook p:290 s:9.10] Table 9-39: the unavailable interrupts come ahead of the data storage interrupt that the DABR causes.
#[test]
fn an_unavailable_unit_interrupts_ahead_of_a_breakpoint() {
    let mut state = thread(PROBLEM & !MSR_FP, 0x1000 | BOTH, DABRX_PRO);
    state.set_gpr(4, 0x1000);
    let lfs = I::Lfs {
        frt: 3,
        ra: 4,
        imm: 0,
    };
    let (verdict, ..) = run(&lfs, &mut state);
    assert_eq!(
        verdict,
        ExecuteVerdict::Fault(PpuFault::Interrupt(PpuInterrupt::FpUnavailable))
    );
}
