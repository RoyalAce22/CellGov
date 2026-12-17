//! A translating thread's access to the last page of the 64-bit effective
//! space reaches its storage, and an access that runs past 2^64 - 1
//! wraps to the page at 0. The same holds for the fetch of the next
//! instruction.
//!
//! [PPC-Book1 p:15 s:1.12.2] In 64-bit mode the effective address arithmetic wraps from 2^64 - 1 to 0.

use crate::mmu::Partition;
use crate::supervisor::{SlbEntry, SupervisorState};
use crate::*;
use cellgov_effects::Effect;
use cellgov_event::UnitId;
use cellgov_exec::{ExecutionContext, ExecutionStepResult, ExecutionUnit, YieldReason};
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory};
use cellgov_ps3_abi::hw::ppu_interrupt as irq;
use cellgov_ps3_abi::hw::ppu_mmu::{PTE_C, PTE_I, PTE_R};
use cellgov_ps3_abi::hw::ppu_supervisor::{MSR_DR, MSR_IR, MSR_ME, MSR_SF, SLB_VALID};
use cellgov_time::Budget;

/// The page table: 2^11 groups from 256 KB to the end of the memory.
const HTAB: u64 = 0x4_0000;
/// The code segment, its VSID, and the real address of its page 0.
const CODE_EA: u64 = 0xC000_0000;
const CODE_VSID: u64 = 0x123;
const CODE_RA: u64 = 0x3000;
/// The last page of the effective space, and its real address. It is
/// page 0xFFFF of the last segment, which uses [`CODE_VSID`].
const TOP_PAGE: u64 = 0xFFFF_FFFF_FFFF_F000;
const TOP_RA: u64 = 0x7000;
/// The VSID of segment 0, and the real address of its page 0, the page
/// at EA 0.
const LOW_VSID: u64 = 0x456;
const LOW_RA: u64 = 0x8000;
/// A real address past the 512 KB the memory holds.
const UNBACKED_RA: u64 = 0x9_0000;
/// Read/write with R and C set, so no access writes the page table.
const RW: u64 = 0b10 | PTE_R | PTE_C;

fn put(mem: &mut GuestMemory, at: u64, bytes: &[u8]) {
    let range = ByteRange::new(GuestAddr::new(at), bytes.len() as u64).unwrap();
    mem.apply_commit(range, bytes).unwrap();
}

/// Writes the entry for page `index` of the segment with `vsid` to slot 0
/// of its primary group.
///
/// The hash is the VSID XOR the page index. The AVPN holds the VSID and
/// the five high bits of the page index.
fn map(mem: &mut GuestMemory, vsid: u64, index: u64, d1: u64) {
    let pteg = HTAB + ((vsid ^ index) & 0x7FF) * 128;
    let d0 = (vsid << 12) | ((index >> 11) << 7) | 1;
    put(mem, pteg, &d0.to_be_bytes());
    put(mem, pteg + 8, &d1.to_be_bytes());
}

/// 512 KB of memory that holds `code` on the code page and maps:
///
/// - the code page;
/// - the last page at [`TOP_RA`];
/// - the page at 0 with doubleword 1 `low`, unless it is `None`.
fn memory(code: &[u32], low: Option<u64>) -> GuestMemory {
    let mut mem = GuestMemory::new(0x8_0000);
    map(&mut mem, CODE_VSID, 0, CODE_RA | RW);
    map(&mut mem, CODE_VSID, 0xFFFF, TOP_RA | RW);
    if let Some(d1) = low {
        map(&mut mem, LOW_VSID, 0, d1);
    }
    for (i, word) in code.iter().enumerate() {
        put(&mut mem, CODE_RA + 4 * i as u64, &word.to_be_bytes());
    }
    mem
}

/// A unit at the code page with MSR `msr`, the page table at [`HTAB`],
/// and SLB entries over the code segment, the last segment and segment 0.
fn kernel_unit(msr: u64) -> PpuExecutionUnit {
    let mut sup = SupervisorState::new(msr);
    sup.slb[0] = SlbEntry {
        esid_v: CODE_EA | SLB_VALID,
        vsid_flags: CODE_VSID << 12,
    };
    sup.slb[1] = SlbEntry {
        esid_v: (TOP_PAGE & !0x0FFF_FFFF) | SLB_VALID,
        vsid_flags: CODE_VSID << 12,
    };
    sup.slb[2] = SlbEntry {
        esid_v: SLB_VALID,
        vsid_flags: LOW_VSID << 12,
    };
    sup.partition = Partition::new(HTAB, 1 << 62, 0, Partition::INITIAL.lb()).unwrap();
    let mut unit = PpuExecutionUnit::new(UnitId::new(0));
    unit.state_mut().set_supervisor(Some(sup));
    unit.state_mut().pc = CODE_EA;
    unit
}

fn run(
    unit: &mut PpuExecutionUnit,
    mem: &GuestMemory,
    budget: u64,
) -> (ExecutionStepResult, Vec<Effect>) {
    let mut effects = Vec::new();
    let r = unit.run_until_yield(
        Budget::new(budget),
        &ExecutionContext::new(mem),
        &mut effects,
    );
    (r, effects)
}

/// Every data read intent's start and length: the reads outside the code
/// page and the page table.
fn reads(effects: &[Effect]) -> Vec<(u64, u64)> {
    effects
        .iter()
        .filter_map(|e| match e {
            Effect::SharedReadIntent { range, .. } => Some((range.start().raw(), range.length())),
            _ => None,
        })
        .filter(|&(at, _)| !(CODE_RA..CODE_RA + 0x1000).contains(&at) && at < HTAB)
        .collect()
}

/// Every write intent's start and bytes, in order.
fn writes(effects: &[Effect]) -> Vec<(u64, Vec<u8>)> {
    effects
        .iter()
        .filter_map(|e| match e {
            Effect::SharedWriteIntent { range, bytes, .. } => {
                Some((range.start().raw(), bytes.bytes().to_vec()))
            }
            _ => None,
        })
        .collect()
}

fn assert_ran(r: &ExecutionStepResult) {
    assert_eq!(
        r.yield_reason,
        YieldReason::BudgetExhausted,
        "{:?}",
        r.local_diagnostics
    );
}

fn lbz(rt: u32, d: u16, ra: u32) -> u32 {
    (34 << 26) | (rt << 21) | (ra << 16) | u32::from(d)
}

fn lwz(rt: u32, d: u16, ra: u32) -> u32 {
    (32 << 26) | (rt << 21) | (ra << 16) | u32::from(d)
}

fn lmw(rt: u32, d: u16, ra: u32) -> u32 {
    (46 << 26) | (rt << 21) | (ra << 16) | u32::from(d)
}

fn stb(rs: u32, d: u16, ra: u32) -> u32 {
    (38 << 26) | (rs << 21) | (ra << 16) | u32::from(d)
}

fn sth(rs: u32, d: u16, ra: u32) -> u32 {
    (44 << 26) | (rs << 21) | (ra << 16) | u32::from(d)
}

fn stw(rs: u32, d: u16, ra: u32) -> u32 {
    (36 << 26) | (rs << 21) | (ra << 16) | u32::from(d)
}

/// [CBE-Handbook p:253 s:9.5.8] A load or store that takes no alignment interrupt but crosses a virtual page boundary is performed through microcode.
#[test]
fn a_load_that_wraps_the_effective_space_reads_the_last_page_then_the_page_at_0() {
    let mut mem = memory(&[lwz(4, 0xFFE, 5)], Some(LOW_RA | RW));
    put(&mut mem, TOP_RA + 0xFFE, &[0x11, 0x22]);
    put(&mut mem, LOW_RA, &[0x33, 0x44]);
    let mut unit = kernel_unit(MSR_SF | MSR_IR | MSR_DR);
    unit.state_mut().set_gpr(5, TOP_PAGE);
    let (r, effects) = run(&mut unit, &mem, 1);
    assert_ran(&r);
    assert_eq!(unit.state().gpr[4], 0x1122_3344);
    assert_eq!(reads(&effects), vec![(TOP_RA + 0xFFE, 2), (LOW_RA, 2)]);
}

#[test]
fn a_store_that_wraps_the_effective_space_writes_the_last_page_then_the_page_at_0() {
    let mem = memory(&[stw(4, 0xFFE, 5)], Some(LOW_RA | RW));
    let mut unit = kernel_unit(MSR_SF | MSR_IR | MSR_DR);
    unit.state_mut().set_gpr(4, 0xAABB_CCDD);
    unit.state_mut().set_gpr(5, TOP_PAGE);
    let (r, effects) = run(&mut unit, &mem, 1);
    assert_ran(&r);
    assert_eq!(
        writes(&effects),
        vec![
            (TOP_RA + 0xFFE, vec![0xAA, 0xBB]),
            (LOW_RA, vec![0xCC, 0xDD])
        ]
    );
}

#[test]
fn loads_after_a_wrapping_store_in_one_batch_read_the_stored_bytes() {
    // The word wraps. The byte below 2^64 and the byte at 0 each lie in
    // one half of the word.
    let code = [
        stw(4, 0xFFE, 5),
        lwz(6, 0xFFE, 5),
        lbz(7, 0xFFF, 5),
        lbz(8, 0, 0),
    ];
    let mem = memory(&code, Some(LOW_RA | RW));
    let mut unit = kernel_unit(MSR_SF | MSR_IR | MSR_DR);
    unit.state_mut().set_gpr(4, 0xAABB_CCDD);
    unit.state_mut().set_gpr(5, TOP_PAGE);
    let (r, _) = run(&mut unit, &mem, 4);
    assert_ran(&r);
    let gpr = &unit.state().gpr;
    assert_eq!((gpr[6], gpr[7], gpr[8]), (0xAABB_CCDD, 0xBB, 0xCC));
}

#[test]
fn a_store_to_the_last_byte_of_the_effective_space_writes_its_real_byte() {
    let mem = memory(&[stb(4, 0xFFF, 5)], None);
    let mut unit = kernel_unit(MSR_SF | MSR_IR | MSR_DR);
    unit.state_mut().set_gpr(4, 0x5A);
    unit.state_mut().set_gpr(5, TOP_PAGE);
    let (r, effects) = run(&mut unit, &mem, 1);
    assert_ran(&r);
    assert_eq!(writes(&effects), vec![(TOP_RA + 0xFFF, vec![0x5A])]);
}

#[test]
fn an_lmw_from_the_last_word_of_the_effective_space_loads_its_next_word_from_0() {
    let mut mem = memory(&[lmw(30, 0xFFC, 5)], Some(LOW_RA | RW));
    put(&mut mem, TOP_RA + 0xFFC, &0x0102_0304u32.to_be_bytes());
    put(&mut mem, LOW_RA, &0x0506_0708u32.to_be_bytes());
    let mut unit = kernel_unit(MSR_SF | MSR_IR | MSR_DR);
    unit.state_mut().set_gpr(5, TOP_PAGE);
    let (r, effects) = run(&mut unit, &mem, 1);
    assert_ran(&r);
    assert_eq!(
        (unit.state().gpr[30], unit.state().gpr[31]),
        (0x0102_0304, 0x0506_0708)
    );
    assert_eq!(reads(&effects), vec![(TOP_RA + 0xFFC, 4), (LOW_RA, 4)]);
}

fn li(rt: u32, imm: u16) -> u32 {
    (14 << 26) | (rt << 21) | u32::from(imm)
}

const LAST_WORD: u64 = u64::MAX - 3;

#[test]
fn the_last_word_of_the_effective_space_runs_and_its_next_instruction_is_at_0() {
    let mut mem = memory(&[], Some(LOW_RA | RW));
    put(&mut mem, TOP_RA + 0xFFC, &li(6, 0x11).to_be_bytes());
    put(&mut mem, LOW_RA, &li(7, 0x22).to_be_bytes());
    let mut unit = kernel_unit(MSR_SF | MSR_IR | MSR_DR);
    unit.state_mut().pc = LAST_WORD;
    let (r, effects) = run(&mut unit, &mem, 2);
    assert_ran(&r);
    let gpr = &unit.state().gpr;
    assert_eq!((gpr[6], gpr[7], unit.state().pc), (0x11, 0x22, 4));
    assert_eq!(reads(&effects), vec![(TOP_RA + 0xFFC, 4), (LOW_RA, 4)]);
}

/// [PPC-Book1 p:24 s:2.4] A branch with LK = 1 sets LR to the address of the next instruction.
#[test]
fn a_branch_and_link_at_the_last_word_of_the_effective_space_links_to_0() {
    // Each branch is unconditional (BO = 20). `bl` and `bcl` go to +8,
    // which is 4 past the wrap; `bclrl` and `bcctrl` go to the LR and the
    // CTR as they were before the link.
    const LR_BEFORE: u64 = 0xAAAA_0000;
    const BO_ALWAYS: u32 = 20;
    // (mnemonic, word, LR before, CTR before, target)
    let cases: [(&str, u32, u64, u64, u64); 4] = [
        (
            "bcctrl",
            (19 << 26) | (BO_ALWAYS << 21) | (528 << 1) | 1,
            LR_BEFORE,
            0x40,
            0x40,
        ),
        (
            "bcl",
            (16 << 26) | (BO_ALWAYS << 21) | 8 | 1,
            LR_BEFORE,
            0,
            4,
        ),
        (
            "bclrl",
            (19 << 26) | (BO_ALWAYS << 21) | (16 << 1) | 1,
            0x20,
            0,
            0x20,
        ),
        ("bl", (18 << 26) | 8 | 1, LR_BEFORE, 0, 4),
    ];
    for (mnemonic, word, lr, ctr, target) in cases {
        let mut mem = memory(&[], Some(LOW_RA | RW));
        put(&mut mem, TOP_RA + 0xFFC, &word.to_be_bytes());
        let mut unit = kernel_unit(MSR_SF | MSR_IR | MSR_DR);
        unit.state_mut().pc = LAST_WORD;
        unit.state_mut().set_lr(lr);
        unit.state_mut().set_ctr(ctr);
        let (r, _) = run(&mut unit, &mem, 1);
        assert_ran(&r);
        assert_eq!(
            (unit.state().lr(), unit.state().pc),
            (0, target),
            "{mnemonic}"
        );
    }
}

/// A block of nine `b +8` runs and a tenth word is past the run limit.
/// The runs merge into one span only when one page holds the whole span.
#[test]
fn a_block_past_the_run_limit_reports_one_span_only_where_one_translation_holds_it() {
    const B_PLUS_8: u32 = 0x4800_0008;
    const B_NEXT_PAGE: u32 = 0x4800_0FC0;
    const NEXT_PAGE_RA: u64 = 0x5000;
    // (name, the ninth word, where the tenth word sits, the fetch reads)
    let cases: [(&str, u32, u64, Vec<(u64, u64)>); 2] = [
        (
            "a span inside one page",
            B_PLUS_8,
            CODE_RA + 0x48,
            vec![(CODE_RA, 0x4C)],
        ),
        (
            "a span across two pages",
            B_NEXT_PAGE,
            NEXT_PAGE_RA,
            (0..=8)
                .map(|k| (CODE_RA + 8 * k, 4))
                .chain([(NEXT_PAGE_RA, 4)])
                .collect(),
        ),
    ];
    for (name, ninth, tenth_at, expected) in cases {
        let mut mem = memory(&[], None);
        map(&mut mem, CODE_VSID, 1, NEXT_PAGE_RA | RW);
        for k in 0..8 {
            put(&mut mem, CODE_RA + 8 * k, &B_PLUS_8.to_be_bytes());
        }
        put(&mut mem, CODE_RA + 0x40, &ninth.to_be_bytes());
        put(&mut mem, tenth_at, &B_PLUS_8.to_be_bytes());
        let mut unit = kernel_unit(MSR_SF | MSR_IR | MSR_DR);
        let (r, effects) = run(&mut unit, &mem, 10);
        assert_ran(&r);
        let fetches: Vec<(u64, u64)> = effects
            .iter()
            .filter_map(|e| match e {
                Effect::SharedReadIntent { range, .. } => {
                    Some((range.start().raw(), range.length()))
                }
                _ => None,
            })
            .filter(|&(at, _)| at < HTAB)
            .collect();
        assert_eq!(fetches, expected, "{name}");
    }
}

/// [PPC-Book3 p:12 s:2.3.1] `sc` with LEV = 1 invokes the hypervisor.
#[test]
fn an_sc_1_at_the_last_word_of_the_effective_space_resumes_at_0_after_its_return() {
    let mut mem = memory(&[], Some(LOW_RA | RW));
    put(&mut mem, TOP_RA + 0xFFC, &0x4400_0022u32.to_be_bytes());
    put(&mut mem, LOW_RA, &li(7, 0x22).to_be_bytes());
    let mut unit = kernel_unit(MSR_SF | MSR_IR | MSR_DR);
    unit.state_mut().pc = LAST_WORD;
    let (r, _) = run(&mut unit, &mem, 1);
    assert_eq!(r.yield_reason, YieldReason::Syscall);
    assert_eq!(unit.state().pc, LAST_WORD);
    let mut effects = Vec::new();
    let ctx = ExecutionContext::with_syscall_return(&mem, &[], 0x77);
    let r = unit.run_until_yield(Budget::new(1), &ctx, &mut effects);
    assert_ran(&r);
    let gpr = &unit.state().gpr;
    assert_eq!((gpr[3], gpr[7], unit.state().pc), (0x77, 0x22, 4));
}

/// [PPC-Book3 p:73 s:5.5.13] A system call interrupt sets SRR0 to the effective address of the instruction after `sc`.
#[test]
fn an_sc_at_the_last_word_of_the_effective_space_sets_srr0_to_0() {
    let mut mem = memory(&[], Some(LOW_RA | RW));
    put(&mut mem, TOP_RA + 0xFFC, &0x4400_0002u32.to_be_bytes());
    let mut unit = kernel_unit(MSR_SF | MSR_IR | MSR_DR);
    unit.state_mut().pc = LAST_WORD;
    let (r, effects) = run(&mut unit, &mem, 1);
    assert_eq!(stop(&r), (None, Some(irq::VECTOR_SYSTEM_CALL)));
    assert_eq!(srr0_and_dar(&r), Some((0, None)));
    assert_eq!(unit.retired_instructions(), 1, "the sc retires");
    assert_eq!(reads(&effects), vec![(TOP_RA + 0xFFC, 4)]);
}

/// The guest fault code of a run's terminal stop, and the vector of the
/// interrupt it recorded.
fn stop(r: &ExecutionStepResult) -> (Option<u32>, Option<u64>) {
    let code = match r.fault {
        Some(cellgov_effects::FaultKind::Guest(code)) => Some(code),
        _ => None,
    };
    (code, r.local_diagnostics.interrupt.map(|i| i.vector))
}

/// The unaligned operands that run from the last page to the page at 0,
/// each with the effective address its instruction computes.
fn wrapping_unaligned_operands() -> [(u32, u64); 2] {
    [
        (lwz(4, 0xFFE, 5), TOP_PAGE + 0xFFE),
        (sth(4, 0xFFF, 5), TOP_PAGE + 0xFFF),
    ]
}

/// The SRR0 and DAR the run's interrupt recorded.
fn srr0_and_dar(r: &ExecutionStepResult) -> Option<(u64, Option<u64>)> {
    r.local_diagnostics.interrupt.map(|i| (i.srr0, i.dar))
}

/// [CBE-Handbook p:253 s:9.5.8] The PPE takes the alignment interrupt for a load or store whose operand is unaligned and in caching-inhibited storage.
/// [PPC-Book3 p:70 s:5.5.8] SRR0 is set to the instruction that caused the interrupt, and DAR to the effective address the instruction computed.
#[test]
fn an_unaligned_access_that_wraps_into_a_caching_inhibited_page_takes_the_alignment_interrupt() {
    for (insn, ea) in wrapping_unaligned_operands() {
        let mem = memory(&[insn], Some(LOW_RA | RW | PTE_I));
        let mut unit = kernel_unit(MSR_SF | MSR_IR | MSR_DR);
        unit.state_mut().set_gpr(5, TOP_PAGE);
        let (r, effects) = run(&mut unit, &mem, 1);
        assert_eq!(
            stop(&r),
            (None, Some(irq::VECTOR_ALIGNMENT)),
            "insn {insn:#x}"
        );
        assert_eq!(
            srr0_and_dar(&r),
            Some((CODE_EA, Some(ea))),
            "insn {insn:#x}"
        );
        assert!(writes(&effects).is_empty(), "insn {insn:#x}");
    }
}

/// [CBE-Handbook p:253 s:9.5.8] An unaligned operand in caching-inhibited storage takes the alignment interrupt, so the access reaches no storage.
/// [PPC-Book3 p:70 s:5.5.8] SRR0 is set to the instruction that caused the interrupt, and DAR to the effective address the instruction computed.
#[test]
fn an_unaligned_access_from_an_unbacked_last_page_into_an_inhibited_page_at_0_takes_alignment() {
    for (insn, ea) in wrapping_unaligned_operands() {
        let mut mem = memory(&[insn], Some(LOW_RA | RW | PTE_I));
        map(&mut mem, CODE_VSID, 0xFFFF, UNBACKED_RA | RW);
        let mut unit = kernel_unit(MSR_SF | MSR_IR | MSR_DR | MSR_ME);
        unit.state_mut().set_gpr(5, TOP_PAGE);
        let (r, effects) = run(&mut unit, &mem, 1);
        assert_eq!(
            stop(&r),
            (None, Some(irq::VECTOR_ALIGNMENT)),
            "insn {insn:#x}"
        );
        assert_eq!(
            srr0_and_dar(&r),
            Some((CODE_EA, Some(ea))),
            "insn {insn:#x}"
        );
        assert!(writes(&effects).is_empty(), "insn {insn:#x}");
    }
}
