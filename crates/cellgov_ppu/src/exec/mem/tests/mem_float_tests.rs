//! Float loads: single-to-double conversion, NaN payload preservation,
//! update forms, and the stfsx/lfsx NaN round trip.

use super::test_support::{run_load_cases, LoadCase, LoadExpect};
use super::*;

/// Every float load that completes, sorted by name.
const FLOAT_LOAD_CASES: &[LoadCase] = &[
    LoadCase {
        name: "lfd",
        insn: PpuInstruction::Lfd {
            frt: 5,
            ra: 1,
            imm: 0,
        },
        mem: (0x10, &0x4010_2030_4050_6070u64.to_be_bytes()),
        gprs: &[(1, 0x10)],
        fprs: &[],
        expect: &[LoadExpect::Fpr(5, 0x4010_2030_4050_6070)],
        ra_after: None,
        note: "8-byte big-endian double",
    },
    LoadCase {
        name: "lfd_nan_payload",
        insn: PpuInstruction::Lfd {
            frt: 5,
            ra: 1,
            imm: 0,
        },
        mem: (0x10, &0x7FF0_0000_0000_0001u64.to_be_bytes()),
        gprs: &[(1, 0x10)],
        fprs: &[],
        expect: &[LoadExpect::Fpr(5, 0x7FF0_0000_0000_0001)],
        ra_after: None,
        note: "lfd copies the 8 bytes, so an SNaN double survives intact",
    },
    LoadCase {
        name: "lfdu",
        insn: PpuInstruction::Lfdu {
            frt: 5,
            ra: 1,
            imm: 8,
        },
        mem: (0x18, &0xDEAD_BEEF_CAFE_BABEu64.to_be_bytes()),
        gprs: &[(1, 0x10)],
        fprs: &[],
        expect: &[LoadExpect::Fpr(5, 0xDEAD_BEEF_CAFE_BABE)],
        ra_after: Some((1, 0x18)),
        note: "",
    },
    LoadCase {
        name: "lfdux",
        insn: PpuInstruction::Lfdux {
            frt: 10,
            ra: 2,
            rb: 3,
        },
        mem: (0x20, &0x4090_AAAA_BBBB_CCCCu64.to_be_bytes()),
        gprs: &[(2, 0x10), (3, 0x10)],
        fprs: &[],
        expect: &[LoadExpect::Fpr(10, 0x4090_AAAA_BBBB_CCCC)],
        ra_after: Some((2, 0x20)),
        note: "",
    },
    LoadCase {
        name: "lfdx",
        insn: PpuInstruction::Lfdx {
            frt: 9,
            ra: 2,
            rb: 3,
        },
        mem: (0x10, &0x4080_1122_3344_5566u64.to_be_bytes()),
        gprs: &[(2, 0x10), (3, 0)],
        fprs: &[],
        expect: &[LoadExpect::Fpr(9, 0x4080_1122_3344_5566)],
        ra_after: None,
        note: "",
    },
    LoadCase {
        name: "lfs",
        insn: PpuInstruction::Lfs {
            frt: 5,
            ra: 1,
            imm: 0,
        },
        mem: (0x10, &0x4000_0000u32.to_be_bytes()),
        gprs: &[(1, 0x10)],
        fprs: &[],
        expect: &[LoadExpect::Fpr(5, 0x4000_0000_0000_0000)],
        ra_after: None,
        note: "2.0 single becomes 2.0 double",
    },
    LoadCase {
        name: "lfsu",
        insn: PpuInstruction::Lfsu {
            frt: 6,
            ra: 1,
            imm: 4,
        },
        mem: (0x14, &0x4040_0000u32.to_be_bytes()),
        gprs: &[(1, 0x10)],
        fprs: &[],
        expect: &[LoadExpect::Fpr(6, 0x4008_0000_0000_0000)],
        ra_after: Some((1, 0x14)),
        note: "3.0 single becomes 3.0 double",
    },
    LoadCase {
        name: "lfsux",
        insn: PpuInstruction::Lfsux {
            frt: 8,
            ra: 4,
            rb: 5,
        },
        mem: (0x44, &0x4040_0000u32.to_be_bytes()),
        gprs: &[(4, 0x40), (5, 4)],
        fprs: &[],
        expect: &[LoadExpect::Fpr(8, 0x4008_0000_0000_0000)],
        ra_after: Some((4, 0x44)),
        note: "3.0 single becomes 3.0 double",
    },
    LoadCase {
        name: "lfsx",
        insn: PpuInstruction::Lfsx {
            frt: 7,
            ra: 4,
            rb: 5,
        },
        mem: (0x40, &0x3FC0_0000u32.to_be_bytes()),
        gprs: &[(4, 0x40), (5, 0)],
        fprs: &[],
        expect: &[LoadExpect::Fpr(7, 0x3FF8_0000_0000_0000)],
        ra_after: None,
        note: "1.5 single becomes 1.5 double",
    },
    // [PPC-Book1 p:103 s:4.6.2] A single NaN loads as WORD0:1, then three copies of WORD1, then WORD2:31 || 0b0^29.
    LoadCase {
        name: "lfsx_nan_payload",
        insn: PpuInstruction::Lfsx {
            frt: 5,
            ra: 3,
            rb: 4,
        },
        mem: (0x10, &0x7F80_1234u32.to_be_bytes()),
        gprs: &[(3, 0x10), (4, 0)],
        fprs: &[],
        expect: &[LoadExpect::Fpr(5, (0x7FFu64 << 52) | (0x001234u64 << 29))],
        ra_after: None,
        note: "SNaN single 0x7F801234 keeps its payload and stays signalling",
    },
];

#[test]
fn float_load_case_table_is_sorted_by_name() {
    for pair in FLOAT_LOAD_CASES.windows(2) {
        assert!(
            pair[0].name < pair[1].name,
            "row {} must sort before row {}",
            pair[0].name,
            pair[1].name
        );
    }
}

#[test]
fn each_float_load_case_writes_its_target_and_updates_ra() {
    run_load_cases(FLOAT_LOAD_CASES);
}

#[test]
fn stfsx_then_lfsx_round_trips_nan_payload() {
    // Round-trip pin: a NaN whose 23 high fraction bits are
    // distinct survives stfsx -> lfsx with the same single bit
    // pattern, after re-expansion in lfsx into double form.
    let frac23: u32 = 0x004A_5A5A;
    let single_nan = (1u32 << 31) | (0xFFu32 << 23) | frac23;
    // Set up FPR with the canonical lfsx-of-this-single result.
    let canonical_fpr = (1u64 << 63) | (0x7FFu64 << 52) | ((frac23 as u64) << 29);

    // stfsx round.
    let mut s = PpuState::new();
    s.set_gpr(4, 0x80);
    s.set_gpr(5, 0);
    s.set_fpr(7, canonical_fpr);
    let mut effects = Vec::new();
    let out = exec_with_mem(
        &PpuInstruction::Stfsx {
            frs: 7,
            ra: 4,
            rb: 5,
        },
        &mut s,
        0,
        &[0u8; 0x200],
        &mut effects,
    );
    assert_eq!(out, ExecuteVerdict::Continue);
    let stored = match &effects[0] {
        Effect::SharedWriteIntent { bytes, .. } => {
            u32::from_be_bytes(bytes.bytes().try_into().unwrap())
        }
        other => panic!("expected SharedWriteIntent, got {other:?}"),
    };
    assert_eq!(stored, single_nan, "stfsx must preserve NaN bit pattern");

    // lfsx round.
    let mut mem = vec![0u8; 0x100];
    mem[0x40..0x44].copy_from_slice(&single_nan.to_be_bytes());
    let mut s2 = PpuState::new();
    s2.set_gpr(3, 0x40);
    s2.set_gpr(4, 0);
    let mut effects2 = Vec::new();
    let out = exec_with_mem(
        &PpuInstruction::Lfsx {
            frt: 8,
            ra: 3,
            rb: 4,
        },
        &mut s2,
        0,
        &mem,
        &mut effects2,
    );
    assert_eq!(out, ExecuteVerdict::Continue);
    assert_eq!(
        s2.fpr[8], canonical_fpr,
        "lfsx-of-NaN must rebuild the spec FPR pattern bit-for-bit"
    );
}
