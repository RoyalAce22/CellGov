//! The GPRs that a load multiple or load string writes before a
//! collision or a hole, read from memory in which each word holds its
//! own address.
//!
//! [CBE-Handbook p:254 s:9.5.9] For an RA in the range, the PPE completes the loads up to the collision and takes the interrupt there.
//! Facts: `topic:hw.ppu_load_store.loads_before_fault`.

use super::*;

/// The value rN holds before the instruction runs.
fn at(r: usize) -> u64 {
    0x100 + 4 * r as u64
}

/// Runs `insn` with r1..r31 holding [`at`]`(r)` and the XER byte count
/// `count`, over `len` bytes at 0 in which each word holds its own
/// address. Returns the verdict and the GPRs.
fn run(insn: PpuInstruction, len: usize, count: u64) -> (ExecuteVerdict, [u64; 32]) {
    let mut s = PpuState::new();
    for r in 1..32 {
        s.set_gpr(r, at(r));
    }
    s.set_xer(count);
    let mem: Vec<u8> = (0..len as u32 / 4)
        .flat_map(|w| (4 * w).to_be_bytes())
        .collect();
    let v = exec_with_mem(&insn, &mut s, 0, &mem, &mut Vec::new());
    (v, *s.gpr.as_array())
}

#[test]
fn an_invalid_load_keeps_the_words_it_loads_ahead_of_the_collision_in_order() {
    // lmw r29, 0(r30): r29 takes the word at r30 = 0x178; r30 and r31 keep theirs.
    let lmw = PpuInstruction::Lmw {
        rt: 29,
        ra: 30,
        imm: 0,
    };
    let (v, gpr) = run(lmw, 0x400, 0);
    assert_eq!(v, ExecuteVerdict::Fault(PpuFault::illegal("lmw")));
    assert_eq!(gpr[29], at(30));
    assert_eq!((gpr[28], gpr[30], gpr[31]), (at(28), at(30), at(31)));

    // lswi r30, r3, 32 wraps r31 -> r0: r30, r31, r0, r1 and r2 take the
    // words from r3 = 0x10C on, and r3 is the collision.
    let lswi = PpuInstruction::Lswi {
        rt: 30,
        ra: 3,
        nb: 0,
    };
    let (v, gpr) = run(lswi, 0x400, 0);
    assert_eq!(v, ExecuteVerdict::Fault(PpuFault::illegal("lswi")));
    for (i, r) in [30, 31, 0, 1, 2].into_iter().enumerate() {
        assert_eq!(gpr[r], at(3) + 4 * i as u64, "r{r}");
    }
    for (r, &value) in gpr.iter().enumerate().take(30).skip(3) {
        assert_eq!(value, at(r), "r{r}");
    }

    // lswx r4, r10, r6 with a count of 12: RB = r6 is the third register,
    // so r4 and r5 take the words from EA = r10 + r6 = 0x240.
    let lswx = PpuInstruction::Lswx {
        rt: 4,
        ra: 10,
        rb: 6,
    };
    let (v, gpr) = run(lswx, 0x400, 12);
    assert_eq!(v, ExecuteVerdict::Fault(PpuFault::illegal("lswx")));
    assert_eq!((gpr[4], gpr[5]), (0x240, 0x244));
    assert_eq!((gpr[3], gpr[6]), (at(3), at(6)));
}

#[test]
fn a_load_that_faults_on_a_hole_keeps_the_registers_it_loaded_ahead_of_it() {
    let lmw = |rt, ra| PpuInstruction::Lmw { rt, ra, imm: 0 };
    let lswi = |rt, ra, nb| PpuInstruction::Lswi { rt, ra, nb };
    // (load, end of memory, the registers from RT up that hold a word). Each
    // load starts at the address that RA holds.
    for (insn, end, rt, ra, loaded) in [
        // Invalid: r26 = 0x168 is the seventh register, and the third word
        // is the first one past the end.
        (lmw(20, 26), 0x170, 20, 26, 2),
        // Invalid: r5 = 0x114 is the second register.
        (lswi(4, 5, 8), 0x114, 4, 5, 0),
        // Valid: r4 = 0x110.
        (lmw(26, 4), 0x11C, 26, 4, 3),
        (lswi(30, 4, 16), 0x11C, 30, 4, 3),
    ] {
        let (v, gpr) = run(insn, end, 0);
        let refused = ExecuteVerdict::MemFault(crate::exec::memory_helpers::unmapped(end as u64));
        assert_eq!(v, refused, "{insn:?}");
        let mut expected: [u64; 32] = std::array::from_fn(|r| if r == 0 { 0 } else { at(r) });
        for i in 0..loaded {
            expected[(rt + i) % 32] = at(ra) + 4 * i as u64;
        }
        assert_eq!(gpr, expected, "{insn:?}");
    }
}
