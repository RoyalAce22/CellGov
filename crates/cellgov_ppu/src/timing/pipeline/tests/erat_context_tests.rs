//! A load in supervisor state waits for the data ERAT again after an
//! `slbie`, `slbia`, `tlbie` or `tlbiel` invalidates the entry of its
//! block, or after the MSR bits that the entry records change.

use crate::instruction::PpuInstruction as I;
use crate::state::PpuState;
use crate::supervisor::{SlbEntry, SupervisorState};
use crate::timing::{classify, PpeTiming};
use cellgov_ps3_abi::hw::ppu_issue as k;
use cellgov_ps3_abi::hw::ppu_mmu::{SLBIE_CLASS, SLB_C};
use cellgov_ps3_abi::hw::ppu_supervisor::{MSR_DR, MSR_PR, MSR_SF, SLB_ESID, SLB_VALID};

/// The address both loads read. Its segment's SLB entry has class 1, and
/// its 4 KB block is in ERAT class 0.
const LINE: u64 = 0x100_0000;
/// The address of a block in ERAT class 1.
const OTHER_CLASS: u64 = LINE + 0x1000;
/// The MSR of the kernel: 64-bit, privileged, data translation on.
const KERNEL: u64 = MSR_SF | MSR_DR;

const LWZ: I = I::Lwz {
    rt: 3,
    ra: 11,
    imm: 0,
};
/// `addi r5,r4,1`, which reads no register a load writes.
const ADDI: I = I::Addi {
    rt: 5,
    ra: 4,
    imm: 1,
};

/// The privileged X-form word `xo` with RB = r12 and L = `l`.
const fn x_word(xo: u32, l: u32) -> u32 {
    (31 << 26) | (l << 21) | (12 << 11) | (xo << 1)
}
const MFMSR: u32 = (31 << 26) | (6 << 21) | (83 << 1);
const SLBIE: u32 = x_word(434, 0);
const SLBIA: u32 = x_word(498, 0);
const TLBIE: u32 = x_word(306, 0);
const TLBIE_LARGE: u32 = x_word(306, 1);
const TLBIEL: u32 = x_word(274, 0);

/// The cycles from the second of two loads of [`LINE`] to the `addi`
/// after it. The first load runs under MSR `first`. Between the loads
/// runs the privileged word `between` with `rb` in r12, and the MSR then
/// becomes `msr`.
fn gap(first: u64, between: u32, rb: u64, msr: u64) -> u64 {
    let mut timing = PpeTiming::new();
    let mut supervisor = SupervisorState::new(first);
    supervisor.slb[0] = SlbEntry {
        esid_v: (LINE & SLB_ESID) | SLB_VALID,
        vsid_flags: SLB_C,
    };
    let mut state = PpuState::new();
    state.set_supervisor(Some(supervisor));
    state.set_gpr(11, LINE);
    state.set_gpr(12, rb);
    let program = [LWZ, I::PpePrivileged { raw: between }, LWZ, ADDI];
    let mut cycles = Vec::new();
    for (i, insn) in program.iter().enumerate() {
        if i == 2 {
            let mut s = state.supervisor().unwrap().clone();
            s.msr = msr;
            state.set_supervisor(Some(s));
        }
        let at = 0x1000 + 4 * i as u64;
        let (ops, n) = classify(insn, &state);
        let issued = timing.retire_instruction(at, &ops[..n], at + 4 * n.max(1) as u64);
        cycles.push(issued[0]);
    }
    cycles[3] - cycles[2]
}

#[test]
fn a_load_after_an_invalidation_of_its_entry_or_a_change_of_msr_mode_waits_for_the_erat() {
    let hit = gap(KERNEL, MFMSR, 0, KERNEL);
    // Each row: its name, the MSR of the first load, the word between the
    // loads, its RB, the MSR of the second load, and whether that load
    // misses. Rows are sorted by name.
    let rows: [(&str, u64, u32, u64, u64, bool); 11] = [
        (
            "a tlbie of a large page",
            KERNEL,
            TLBIE_LARGE,
            OTHER_CLASS,
            KERNEL,
            true,
        ),
        (
            "a tlbie of another class",
            KERNEL,
            TLBIE,
            OTHER_CLASS,
            KERNEL,
            false,
        ),
        (
            "a tlbie of the block's class",
            KERNEL,
            TLBIE,
            LINE,
            KERNEL,
            true,
        ),
        (
            "a tlbiel of the block's class",
            KERNEL,
            TLBIEL,
            LINE,
            KERNEL,
            true,
        ),
        ("an mfmsr", KERNEL, MFMSR, 0, KERNEL, false),
        ("an slbia", KERNEL, SLBIA, 0, KERNEL, true),
        // [CBE-Handbook p:99 s:4.2.8.1] An access in real mode has class 0.
        (
            "an slbie of class 0 after loads in real mode",
            MSR_SF,
            SLBIE,
            LINE,
            MSR_SF,
            true,
        ),
        (
            "an slbie of the other class",
            KERNEL,
            SLBIE,
            LINE,
            KERNEL,
            false,
        ),
        (
            "an slbie of the segment's class",
            KERNEL,
            SLBIE,
            LINE | SLBIE_CLASS,
            KERNEL,
            true,
        ),
        ("problem state", KERNEL, MFMSR, 0, KERNEL | MSR_PR, true),
        ("real mode", KERNEL, MFMSR, 0, MSR_SF, true),
    ];
    for (name, first, between, rb, msr, misses) in rows {
        let want = if misses {
            hit + k::PPU_DERAT_MISS_CYCLES
        } else {
            hit
        };
        assert_eq!(gap(first, between, rb, msr), want, "{name}");
    }
}
