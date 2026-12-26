//! Loads and stores that fault or yield before they can write registers.

use super::test_support::{run_fault_cases, FaultCase};
use super::*;
use crate::exec::memory_helpers::unmapped;

/// Every load or store that faults without a register write, sorted by
/// name.
fn fault_cases() -> Vec<FaultCase> {
    vec![
        // [PPC-Book1 p:34 s:3.3.2] lbzux with RA=0 is an invalid form.
        FaultCase {
            name: "lbzux_ra_zero",
            insn: PpuInstruction::Lbzux {
                rt: 3,
                ra: 0,
                rb: 5,
            },
            mem: (0x100, 0xAA),
            gprs: &[(3, 0x77), (5, 0x10)],
            fprs: &[],
            buffer_full: false,
            expect: ExecuteVerdict::Fault(PpuFault::illegal("lbzux")),
            note: "",
        },
        // [PPC-Book1 p:39 s:3.3.2] ldux with RA=0 is an invalid form.
        FaultCase {
            name: "ldux_ra_zero",
            insn: PpuInstruction::Ldux {
                rt: 3,
                ra: 0,
                rb: 5,
            },
            mem: (0x100, 0xAA),
            gprs: &[(3, 0x77), (5, 0x10)],
            fprs: &[],
            buffer_full: false,
            expect: ExecuteVerdict::Fault(PpuFault::illegal("ldux")),
            note: "",
        },
        // [PPC-Book1 p:105 s:4.6.2] lfdu with RA=0 is an invalid form.
        FaultCase {
            name: "lfdu_ra_zero",
            insn: PpuInstruction::Lfdu {
                frt: 5,
                ra: 0,
                imm: 0,
            },
            mem: (0x100, 0x3F),
            gprs: &[],
            fprs: &[(5, 0x77)],
            buffer_full: false,
            expect: ExecuteVerdict::Fault(PpuFault::illegal("lfdu")),
            note: "",
        },
        FaultCase {
            name: "lfdux_unmapped",
            insn: PpuInstruction::Lfdux {
                frt: 10,
                ra: 2,
                rb: 3,
            },
            mem: (0x100, 0),
            gprs: &[(2, 0x2000_0000), (3, 0x40)],
            fprs: &[],
            buffer_full: false,
            expect: ExecuteVerdict::MemFault(unmapped(0x2000_0040)),
            note: "RA is written only after the load succeeds",
        },
        // [PPC-Book1 p:104 s:4.6.2] lfsu with RA=0 is an invalid form.
        FaultCase {
            name: "lfsu_ra_zero",
            insn: PpuInstruction::Lfsu {
                frt: 5,
                ra: 0,
                imm: 0,
            },
            mem: (0x100, 0x3F),
            gprs: &[],
            fprs: &[(5, 0x77)],
            buffer_full: false,
            expect: ExecuteVerdict::Fault(PpuFault::illegal("lfsu")),
            note: "",
        },
        FaultCase {
            name: "lfsux_unmapped",
            insn: PpuInstruction::Lfsux {
                frt: 9,
                ra: 4,
                rb: 5,
            },
            mem: (0x100, 0),
            gprs: &[(4, 0x1000_0000), (5, 0x40)],
            fprs: &[],
            buffer_full: false,
            expect: ExecuteVerdict::MemFault(unmapped(0x1000_0040)),
            note: "EA lies far outside the region; a handler that wrote RA before \
                   checking the load would break the on-success-only rule",
        },
        // [PPC-Book1 p:36 s:3.3.2] lhau with RA=0 is an invalid form.
        FaultCase {
            name: "lhau_ra_zero",
            insn: PpuInstruction::Lhau {
                rt: 3,
                ra: 0,
                imm: 0,
            },
            mem: (0x100, 0xAA),
            gprs: &[(3, 0x77)],
            fprs: &[],
            buffer_full: false,
            expect: ExecuteVerdict::Fault(PpuFault::illegal("lhau")),
            note: "",
        },
        FaultCase {
            name: "lhau_unmapped",
            insn: PpuInstruction::Lhau {
                rt: 3,
                ra: 1,
                imm: 0x40,
            },
            mem: (0x100, 0),
            gprs: &[(1, 0x1000_0000)],
            fprs: &[],
            buffer_full: false,
            expect: ExecuteVerdict::MemFault(unmapped(0x1000_0040)),
            note: "RA is written only after the load succeeds",
        },
        // [PPC-Book1 p:35 s:3.3.2] lhzux with RA=0 is an invalid form.
        FaultCase {
            name: "lhzux_ra_zero",
            insn: PpuInstruction::Lhzux {
                rt: 3,
                ra: 0,
                rb: 5,
            },
            mem: (0x100, 0xAA),
            gprs: &[(3, 0x77), (5, 0x10)],
            fprs: &[],
            buffer_full: false,
            expect: ExecuteVerdict::Fault(PpuFault::illegal("lhzux")),
            note: "",
        },
        FaultCase {
            name: "lwz_unmapped",
            insn: PpuInstruction::Lwz {
                rt: 3,
                ra: 1,
                imm: 8,
            },
            mem: (0, 0),
            gprs: &[(1, 0x1000)],
            fprs: &[],
            buffer_full: false,
            expect: ExecuteVerdict::MemFault(unmapped(0x1008)),
            note: "no region is mapped; the fault names EA",
        },
        // [PPC-Book1 p:37 s:3.3.2] lwzu with RA=RT is an invalid form.
        FaultCase {
            name: "lwzu_ra_eq_rt",
            insn: PpuInstruction::Lwzu {
                rt: 3,
                ra: 3,
                imm: 0,
            },
            mem: (0x100, 0xAA),
            gprs: &[(3, 0x10)],
            fprs: &[],
            buffer_full: false,
            expect: ExecuteVerdict::Fault(PpuFault::illegal("lwzu")),
            note: "the EA write to RA would clobber RT",
        },
        // [PPC-Book1 p:37 s:3.3.2] lwzu with RA=0 is an invalid form.
        FaultCase {
            name: "lwzu_ra_zero",
            insn: PpuInstruction::Lwzu {
                rt: 3,
                ra: 0,
                imm: 0,
            },
            mem: (0x100, 0xAA),
            gprs: &[(3, 0x77)],
            fprs: &[],
            buffer_full: false,
            expect: ExecuteVerdict::Fault(PpuFault::illegal("lwzu")),
            note: "RA=0 has no base register to update",
        },
        // [PPC-Book1 p:37 s:3.3.2] lwzux with RA=0 is an invalid form.
        FaultCase {
            name: "lwzux_ra_zero",
            insn: PpuInstruction::Lwzux {
                rt: 3,
                ra: 0,
                rb: 5,
            },
            mem: (0x100, 0xAA),
            gprs: &[(3, 0x77), (5, 0x10)],
            fprs: &[],
            buffer_full: false,
            expect: ExecuteVerdict::Fault(PpuFault::illegal("lwzux")),
            note: "",
        },
        FaultCase {
            name: "lwzux_unmapped",
            insn: PpuInstruction::Lwzux {
                rt: 3,
                ra: 4,
                rb: 5,
            },
            mem: (0x40, 0),
            gprs: &[(4, 0x1000_0000), (5, 0x40)],
            fprs: &[],
            buffer_full: false,
            expect: ExecuteVerdict::MemFault(unmapped(0x1000_0040)),
            note: "RA is written only after the load succeeds",
        },
        FaultCase {
            name: "stfdu_buffer_full",
            insn: PpuInstruction::Stfdu {
                frs: 6,
                ra: 1,
                imm: 0x80,
            },
            mem: (0x4000, 0),
            gprs: &[(1, 0x2000)],
            fprs: &[(6, 0xDEAD_BEEF_CAFE_F00D)],
            buffer_full: true,
            expect: ExecuteVerdict::BufferFull,
            note: "RA stays put so a retry after the flush does not advance it twice",
        },
        FaultCase {
            name: "stfdux_buffer_full",
            insn: PpuInstruction::Stfdux {
                frs: 2,
                ra: 4,
                rb: 5,
            },
            mem: (0x200, 0),
            gprs: &[(4, 0x60), (5, 0x8)],
            fprs: &[(2, 0xDEAD_BEEF_CAFE_BABE)],
            buffer_full: true,
            expect: ExecuteVerdict::BufferFull,
            note: "RA stays put so a retry after the flush does not advance it twice",
        },
        FaultCase {
            name: "stfsu_buffer_full",
            insn: PpuInstruction::Stfsu {
                frs: 5,
                ra: 1,
                imm: 0x40,
            },
            mem: (0x4000, 0),
            gprs: &[(1, 0x1000)],
            fprs: &[(5, 0x3FF8_0000_0000_0000)],
            buffer_full: true,
            expect: ExecuteVerdict::BufferFull,
            note: "FRS holds 1.5; the same contract as the integer stwu",
        },
        FaultCase {
            name: "stfsux_buffer_full",
            insn: PpuInstruction::Stfsux {
                frs: 3,
                ra: 4,
                rb: 5,
            },
            mem: (0x200, 0),
            gprs: &[(4, 0x80), (5, 0x10)],
            fprs: &[(3, 0x4040_0000_0000_0000)],
            buffer_full: true,
            expect: ExecuteVerdict::BufferFull,
            note: "RA stays put so a retry after the flush sees the same state",
        },
        // [PPC-Book1 p:42 s:3.3.3] stwu with RA=0 is an invalid form.
        FaultCase {
            name: "stwu_ra_zero",
            insn: PpuInstruction::Stwu {
                rs: 3,
                ra: 0,
                imm: 0x10,
            },
            mem: (0x100, 0),
            gprs: &[(3, 0xDEAD_BEEF)],
            fprs: &[],
            buffer_full: false,
            expect: ExecuteVerdict::Fault(PpuFault::illegal("stwu")),
            note: "nothing is staged",
        },
    ]
}

#[test]
fn fault_case_table_is_sorted_by_name() {
    let cases = fault_cases();
    for pair in cases.windows(2) {
        assert!(
            pair[0].name < pair[1].name,
            "row {} must sort before row {}",
            pair[0].name,
            pair[1].name
        );
    }
}

#[test]
fn each_fault_case_returns_its_verdict_and_writes_no_register() {
    run_fault_cases(&fault_cases());
}
