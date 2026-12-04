//! Stores: fixed-point, float and byte-reversed D/DS/X-form and update
//! forms, stmw, and dcbz block zeroing.

use super::test_support::{run_store_cases, StoreCase};
use super::*;

/// Fraction of the double NaN in the `stfsx_nan_payload` row; its low
/// 29 bits do not reach the single.
const NAN_FRAC52: u64 = 0x000A_BCDE_DEAD_BEEF;
const NAN_DOUBLE: u64 = (1u64 << 63) | (0x7FFu64 << 52) | NAN_FRAC52;
const NAN_SINGLE: u32 = (1u32 << 31) | (0xFFu32 << 23) | ((NAN_FRAC52 >> 29) & 0x007F_FFFF) as u32;

/// Every store that completes with one staged write, sorted by name.
const STORE_CASES: &[StoreCase] = &[
    // [CBE-Handbook p:734 s:A.2.1] sdbrx stores RS byte-reversed.
    StoreCase {
        name: "sdbrx",
        insn: PpuInstruction::Sdbrx {
            rs: 5,
            ra: 1,
            rb: 2,
        },
        gprs: &[(1, 0x100), (2, 0), (5, 0x0102_0304_0506_0708)],
        fprs: &[],
        expect: (0x100, &0x0807_0605_0403_0201u64.to_be_bytes()),
        ra_after: None,
        note: "",
    },
    // [PPC-Book1 p:40 s:3.3.3] stbu stores the low byte and writes EA to RA.
    StoreCase {
        name: "stbu",
        insn: PpuInstruction::Stbu {
            rs: 6,
            ra: 1,
            imm: -4,
        },
        gprs: &[(1, 0x20), (6, 0xAB)],
        fprs: &[],
        expect: (0x1C, &[0xAB]),
        ra_after: Some((1, 0x1C)),
        note: "EA = 0x20 + (-4); RA receives EA after the store",
    },
    // [PPC-Book1 p:40 s:3.3.3] stbux stores the low byte and writes EA to RA.
    StoreCase {
        name: "stbux",
        insn: PpuInstruction::Stbux {
            rs: 5,
            ra: 1,
            rb: 2,
        },
        gprs: &[(1, 0x100), (2, 0x1), (5, 0x33)],
        fprs: &[],
        expect: (0x101, &[0x33]),
        ra_after: Some((1, 0x101)),
        note: "",
    },
    // [PPC-Book1 p:40 s:3.3.3] stbx stores the low byte of RS.
    StoreCase {
        name: "stbx",
        insn: PpuInstruction::Stbx {
            rs: 5,
            ra: 1,
            rb: 2,
        },
        gprs: &[(1, 0x100), (2, 0x4), (5, 0xFFFF_FFFF_FFFF_FF42)],
        fprs: &[],
        expect: (0x104, &[0x42]),
        ra_after: None,
        note: "only the low byte of RS is stored",
    },
    // [PPC-Book1 p:43 s:3.3.3] std stores RS as 8 big-endian bytes.
    StoreCase {
        name: "std",
        insn: PpuInstruction::Std {
            rs: 5,
            ra: 1,
            imm: 0x10,
        },
        gprs: &[(1, 0x100), (5, 0x0123_4567_89AB_CDEF)],
        fprs: &[],
        expect: (0x110, &0x0123_4567_89AB_CDEFu64.to_be_bytes()),
        ra_after: None,
        note: "",
    },
    // [PPC-Book1 p:43 s:3.3.3] stdu stores RS and writes EA to RA.
    StoreCase {
        name: "stdu",
        insn: PpuInstruction::Stdu {
            rs: 5,
            ra: 1,
            imm: -8,
        },
        gprs: &[(1, 0x100), (5, 0xCAFE_F00D_DEAD_BEEF)],
        fprs: &[],
        expect: (0xF8, &0xCAFE_F00D_DEAD_BEEFu64.to_be_bytes()),
        ra_after: Some((1, 0xF8)),
        note: "",
    },
    // [PPC-Book1 p:43 s:3.3.3] stdux stores RS and writes EA to RA.
    StoreCase {
        name: "stdux",
        insn: PpuInstruction::Stdux {
            rs: 3,
            ra: 4,
            rb: 5,
        },
        gprs: &[(3, 0xDEAD_BEEF_CAFE_F00D), (4, 0x1000), (5, 0x40)],
        fprs: &[],
        expect: (0x1040, &0xDEAD_BEEF_CAFE_F00Du64.to_be_bytes()),
        ra_after: Some((4, 0x1040)),
        note: "",
    },
    // [PPC-Book1 p:43 s:3.3.3] stdx stores RS at RA + RB.
    StoreCase {
        name: "stdx",
        insn: PpuInstruction::Stdx {
            rs: 5,
            ra: 1,
            rb: 2,
        },
        gprs: &[(1, 0x100), (2, 0x8), (5, 0x0011_2233_4455_6677)],
        fprs: &[],
        expect: (0x108, &0x0011_2233_4455_6677u64.to_be_bytes()),
        ra_after: None,
        note: "",
    },
    // [PPC-Book1 p:108 s:4.6.3] stfdu stores FRS verbatim and writes EA to RA.
    StoreCase {
        name: "stfdu",
        insn: PpuInstruction::Stfdu {
            frs: 1,
            ra: 1,
            imm: -8,
        },
        gprs: &[(1, 0x100)],
        fprs: &[(1, 0xDEAD_BEEF_CAFE_BABE)],
        expect: (0xF8, &0xDEAD_BEEF_CAFE_BABEu64.to_be_bytes()),
        ra_after: Some((1, 0xF8)),
        note: "",
    },
    // [PPC-Book1 p:108 s:4.6.3] stfdu stores FRS verbatim and writes EA to RA.
    StoreCase {
        name: "stfdu_disp_minus_16",
        insn: PpuInstruction::Stfdu {
            frs: 2,
            ra: 1,
            imm: -16,
        },
        gprs: &[(1, 0x100)],
        fprs: &[(2, 0x3FF8_0000_0000_0001)],
        expect: (0xF0, &0x3FF8_0000_0000_0001u64.to_be_bytes()),
        ra_after: Some((1, 0xF0)),
        note: "the low fraction bit of the double survives the store",
    },
    // [PPC-Book1 p:108 s:4.6.3] stfdux stores FRS verbatim and writes EA to RA.
    StoreCase {
        name: "stfdux",
        insn: PpuInstruction::Stfdux {
            frs: 2,
            ra: 4,
            rb: 5,
        },
        gprs: &[(4, 0x60), (5, 0x8)],
        fprs: &[(2, 0xDEAD_BEEF_CAFE_BABE)],
        expect: (0x68, &0xDEAD_BEEF_CAFE_BABEu64.to_be_bytes()),
        ra_after: Some((4, 0x68)),
        note: "",
    },
    // [PPC-Book1 p:108 s:4.6.3] stfdx stores FRS verbatim at RA + RB.
    StoreCase {
        name: "stfdx",
        insn: PpuInstruction::Stfdx {
            frs: 2,
            ra: 4,
            rb: 5,
        },
        gprs: &[(4, 0x80), (5, 0x10)],
        fprs: &[(2, 0xC020_FFFF_0000_1111)],
        expect: (0x90, &0xC020_FFFF_0000_1111u64.to_be_bytes()),
        ra_after: None,
        note: "",
    },
    // [PPC-Book1 p:109 s:4.6.3] stfiwx stores the low 32 bits of FRS verbatim.
    StoreCase {
        name: "stfiwx",
        insn: PpuInstruction::Stfiwx {
            frs: 13,
            ra: 4,
            rb: 5,
        },
        gprs: &[(4, 0x1000), (5, 0x20)],
        fprs: &[(13, 0x4040_4040_1234_5678)],
        expect: (0x1020, &0x1234_5678u32.to_be_bytes()),
        ra_after: None,
        note: "low 32 bits of the FPR pattern, no single round-convert",
    },
    // [PPC-Book1 p:107 s:4.6.3] stfs converts FRS to single precision.
    StoreCase {
        name: "stfs",
        insn: PpuInstruction::Stfs {
            frs: 5,
            ra: 1,
            imm: 0,
        },
        gprs: &[(1, 0x100)],
        fprs: &[(5, 0x3FF8_0000_0000_0000)],
        expect: (0x100, &0x3FC0_0000u32.to_be_bytes()),
        ra_after: None,
        note: "1.5 double -> 1.5f single",
    },
    // [PPC-Book1 p:107 s:4.6.3] stfsu converts FRS to single and writes EA to RA.
    StoreCase {
        name: "stfsu",
        insn: PpuInstruction::Stfsu {
            frs: 13,
            ra: 8,
            imm: 8,
        },
        gprs: &[(8, 0x2000)],
        fprs: &[(13, 0x4000_0000_0000_0000)],
        expect: (0x2008, &0x4000_0000u32.to_be_bytes()),
        ra_after: Some((8, 0x2008)),
        note: "2.0 double -> 2.0f single",
    },
    // [PPC-Book1 p:107 s:4.6.3] stfsux converts FRS to single and writes EA to RA.
    StoreCase {
        name: "stfsux",
        insn: PpuInstruction::Stfsux {
            frs: 3,
            ra: 4,
            rb: 5,
        },
        gprs: &[(4, 0x40), (5, 0x4)],
        fprs: &[(3, 0x4040_0000_0000_0000)],
        expect: (0x44, &0x4200_0000u32.to_be_bytes()),
        ra_after: Some((4, 0x44)),
        note: "32.0 double -> 32.0f single",
    },
    // [PPC-Book1 p:107 s:4.6.3] stfsx converts FRS to single precision.
    StoreCase {
        name: "stfsx",
        insn: PpuInstruction::Stfsx {
            frs: 6,
            ra: 4,
            rb: 5,
        },
        gprs: &[(4, 0x100), (5, 0x4)],
        fprs: &[(6, 0x3FF8_0000_0000_0000)],
        expect: (0x104, &0x3FC0_0000u32.to_be_bytes()),
        ra_after: None,
        note: "1.5 double -> 1.5f single",
    },
    // [PPC-Book1 p:106 s:4.6.3] a NaN needs no denormalization: WORD0:1 <- FRS0:1, WORD2:31 <- FRS5:34.
    StoreCase {
        name: "stfsx_nan_payload",
        insn: PpuInstruction::Stfsx {
            frs: 6,
            ra: 4,
            rb: 5,
        },
        gprs: &[(4, 0x80), (5, 0)],
        fprs: &[(6, NAN_DOUBLE)],
        expect: (0x80, &NAN_SINGLE.to_be_bytes()),
        ra_after: None,
        note: "NaN sign, all-ones exponent and top 23 fraction bits kept",
    },
    // [PPC-Book1 p:45 s:3.3.4] sthbrx stores the low halfword of RS byte-reversed.
    StoreCase {
        name: "sthbrx",
        insn: PpuInstruction::Sthbrx {
            rs: 5,
            ra: 1,
            rb: 2,
        },
        gprs: &[(1, 0x100), (2, 0), (5, 0xFFFF_FFFF_FFFF_1234)],
        fprs: &[],
        expect: (0x100, &0x3412u16.to_be_bytes()),
        ra_after: None,
        note: "",
    },
    // [PPC-Book1 p:41 s:3.3.3] sthu stores the low halfword and writes EA to RA.
    StoreCase {
        name: "sthu",
        insn: PpuInstruction::Sthu {
            rs: 5,
            ra: 1,
            imm: -8,
        },
        gprs: &[(1, 0x40), (5, 0xBEEF)],
        fprs: &[],
        expect: (0x38, &0xBEEFu16.to_be_bytes()),
        ra_after: Some((1, 0x38)),
        note: "",
    },
    // [PPC-Book1 p:41 s:3.3.3] sthux stores the low halfword and writes EA to RA.
    StoreCase {
        name: "sthux",
        insn: PpuInstruction::Sthux {
            rs: 5,
            ra: 1,
            rb: 2,
        },
        gprs: &[(1, 0x100), (2, 0x4), (5, 0xCAFE)],
        fprs: &[],
        expect: (0x104, &0xCAFEu16.to_be_bytes()),
        ra_after: Some((1, 0x104)),
        note: "",
    },
    // [PPC-Book1 p:41 s:3.3.3] sthx stores the low halfword of RS.
    StoreCase {
        name: "sthx",
        insn: PpuInstruction::Sthx {
            rs: 5,
            ra: 1,
            rb: 2,
        },
        gprs: &[(1, 0x100), (2, 0x2), (5, 0xFFFF_FFFF_FFFF_BEEF)],
        fprs: &[],
        expect: (0x102, &0xBEEFu16.to_be_bytes()),
        ra_after: None,
        note: "only the low halfword of RS is stored",
    },
    // [PPC-Book1 p:42 s:3.3.3] stw stores the low word of RS.
    StoreCase {
        name: "stw",
        insn: PpuInstruction::Stw {
            rs: 5,
            ra: 1,
            imm: 0,
        },
        gprs: &[(1, 0x1000), (5, 0xDEAD_BEEF)],
        fprs: &[],
        expect: (0x1000, &0xDEAD_BEEFu32.to_be_bytes()),
        ra_after: None,
        note: "",
    },
    // [PPC-Book1 p:45 s:3.3.4] stwbrx stores the low word of RS byte-reversed.
    StoreCase {
        name: "stwbrx",
        insn: PpuInstruction::Stwbrx {
            rs: 5,
            ra: 1,
            rb: 2,
        },
        gprs: &[(1, 0x100), (2, 0), (5, 0xFFFF_FFFF_AABB_CCDD)],
        fprs: &[],
        expect: (0x100, &0xDDCC_BBAAu32.to_be_bytes()),
        ra_after: None,
        note: "",
    },
    // [PPC-Book1 p:42 s:3.3.3] stwux stores the low word and writes EA to RA.
    StoreCase {
        name: "stwux",
        insn: PpuInstruction::Stwux {
            rs: 5,
            ra: 1,
            rb: 2,
        },
        gprs: &[(1, 0x100), (2, 0x8), (5, 0xDEAD_BEEF)],
        fprs: &[],
        expect: (0x108, &0xDEAD_BEEFu32.to_be_bytes()),
        ra_after: Some((1, 0x108)),
        note: "",
    },
    // [PPC-Book1 p:42 s:3.3.3] stwx stores the low word of RS at RA + RB.
    StoreCase {
        name: "stwx",
        insn: PpuInstruction::Stwx {
            rs: 5,
            ra: 1,
            rb: 2,
        },
        gprs: &[(1, 0x100), (2, 0x10), (5, 0xDEAD_BEEF)],
        fprs: &[],
        expect: (0x110, &0xDEAD_BEEFu32.to_be_bytes()),
        ra_after: None,
        note: "",
    },
];

#[test]
fn store_case_table_is_sorted_by_name() {
    for pair in STORE_CASES.windows(2) {
        assert!(
            pair[0].name < pair[1].name,
            "row {} must sort before row {}",
            pair[0].name,
            pair[1].name
        );
    }
}

#[test]
fn each_store_case_stages_its_one_write_and_updates_ra() {
    run_store_cases(STORE_CASES);
}

#[test]
fn dcbz_zeroes_128_byte_aligned_block() {
    // Buffer spans three cache lines with sentinel bytes before and
    // after the target block so we can confirm dcbz does not spill.
    let base = 0x1000u64;
    let mut mem = vec![0xAAu8; 384];
    let mut s = PpuState::new();
    // ea = 0x1000 + 100 = 0x1064; aligned block starts at 0x1000.
    s.set_gpr(3, 100);
    s.set_gpr(4, 0x1000);
    let mut effects = Vec::new();
    let v = exec_with_mem(
        &PpuInstruction::Dcbz { ra: 3, rb: 4 },
        &mut s,
        base,
        &mem,
        &mut effects,
    );
    assert_eq!(v, ExecuteVerdict::Continue);
    // Reconstruct what committed memory would look like after the 16
    // SharedWriteIntent effects land.
    for eff in &effects {
        if let Effect::SharedWriteIntent { range, bytes, .. } = eff {
            let start = (range.start().raw() - base) as usize;
            let end = start + range.length() as usize;
            mem[start..end].copy_from_slice(bytes.bytes());
        }
    }
    // Bytes outside the 128-byte aligned block are untouched.
    for (i, b) in mem.iter().enumerate().take(384) {
        let in_block = i < 128;
        let expected = if in_block { 0 } else { 0xAA };
        assert_eq!(*b, expected, "mem[{i}] (in_block={in_block})");
    }
    assert_eq!(effects.len(), 16, "16 doubleword zero effects");
}

#[test]
fn dcbz_ea_is_aligned_down_to_block_boundary() {
    let base = 0x2000u64;
    let mem = vec![0xFFu8; 256];
    let mut s = PpuState::new();
    // EA = 0x2000 + 0x7F = 0x207F. Aligned EA = 0x2000.
    s.set_gpr(3, 0x7F);
    s.set_gpr(4, 0x2000);
    let mut effects = Vec::new();
    let v = exec_with_mem(
        &PpuInstruction::Dcbz { ra: 3, rb: 4 },
        &mut s,
        base,
        &mem,
        &mut effects,
    );
    assert_eq!(v, ExecuteVerdict::Continue);
    // All effect ranges must start in [0x2000, 0x2080).
    for eff in &effects {
        if let Effect::SharedWriteIntent { range, .. } = eff {
            let addr = range.start().raw();
            assert!(
                (0x2000..0x2080).contains(&addr),
                "effect addr 0x{addr:x} outside aligned block [0x2000, 0x2080)",
            );
        }
    }
}

#[test]
fn dcbz_increments_counter_on_each_execution() {
    let base = 0x1000u64;
    let mem = vec![0u8; 384];
    let mut s = PpuState::new();
    assert_eq!(s.dcbz_executed, 0);
    s.set_gpr(3, 0);
    s.set_gpr(4, 0x1000);
    let mut effects = Vec::new();
    exec_with_mem(
        &PpuInstruction::Dcbz { ra: 3, rb: 4 },
        &mut s,
        base,
        &mem,
        &mut effects,
    );
    assert_eq!(s.dcbz_executed, 1);
    exec_with_mem(
        &PpuInstruction::Dcbz { ra: 3, rb: 4 },
        &mut s,
        base,
        &mem,
        &mut effects,
    );
    assert_eq!(s.dcbz_executed, 2);
}

#[test]
fn dcbz_pre_checks_capacity_for_full_block() {
    // Buffer with 50 entries leaves 14 slots -- not enough for
    // dcbz's 16 doubleword stores.
    let mut s = PpuState::new();
    s.set_gpr(1, 0x2000);
    s.set_gpr(2, 0);
    let mut effects = Vec::new();
    let mut store_buf = StoreBuffer::new();
    for i in 0..50 {
        store_buf.insert((i as u64) * 8, 8, 0).expect("staged");
    }
    let v = execute(
        &PpuInstruction::Dcbz { ra: 1, rb: 2 },
        &mut s,
        UnitId::new(0),
        &[cellgov_mem::RegionView::plain(0, &[0u8; 0x4000])],
        &mut effects,
        &mut store_buf,
    );
    assert_eq!(v, ExecuteVerdict::BufferFull);
    assert_eq!(
        store_buf.len(),
        50,
        "dcbz must not stage any stores when capacity is insufficient"
    );
}

#[test]
fn stwu_with_ra_zero_faults_as_an_invalid_form() {
    let mut s = PpuState::new();
    s.set_gpr(3, 0xDEAD_BEEF);
    let before = *s.gpr.as_array();
    let mut effects = Vec::new();
    let v = exec_with_mem(
        &PpuInstruction::Stwu {
            rs: 3,
            ra: 0,
            imm: 0x10,
        },
        &mut s,
        0,
        &[0u8; 0x100],
        &mut effects,
    );
    assert_eq!(v, ExecuteVerdict::Fault(PpuFault::illegal("stwu")));
    assert_eq!(*s.gpr.as_array(), before);
    assert!(effects.is_empty(), "nothing is staged: {effects:?}");
}

#[test]
fn stmw_emits_words_starting_at_rs_through_r31() {
    let mut s = PpuState::new();
    s.set_gpr(1, 0x100);
    s.set_gpr(29, 0x1111_2222);
    s.set_gpr(30, 0x3333_4444);
    s.set_gpr(31, 0x5555_6666);
    let mut effects = Vec::new();
    exec_with_mem(
        &PpuInstruction::Stmw {
            rs: 29,
            ra: 1,
            imm: 0,
        },
        &mut s,
        0,
        &[0u8; 0x200],
        &mut effects,
    );
    let writes: Vec<(u64, [u8; 4])> = effects
        .iter()
        .filter_map(|e| match e {
            Effect::SharedWriteIntent { range, bytes, .. } => {
                let b: [u8; 4] = bytes.bytes().try_into().ok()?;
                Some((range.start().raw(), b))
            }
            _ => None,
        })
        .collect();
    assert_eq!(writes.len(), 3);
    assert_eq!(writes[0], (0x100, 0x1111_2222u32.to_be_bytes()));
    assert_eq!(writes[1], (0x104, 0x3333_4444u32.to_be_bytes()));
    assert_eq!(writes[2], (0x108, 0x5555_6666u32.to_be_bytes()));
}
