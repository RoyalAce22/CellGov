//! Fixed-point loads: D/DS/X-form, update forms, sign extension, lmw,
//! and loads that read across views or through the store buffer.

use super::test_support::{run_load_cases, LoadCase, LoadExpect};
use super::*;

const ALL_ONES: u64 = 0xFFFF_FFFF_FFFF_FFFF;

/// Every fixed-point load that completes, sorted by name.
const LOAD_CASES: &[LoadCase] = &[
    LoadCase {
        name: "lbz",
        insn: PpuInstruction::Lbz {
            rt: 3,
            ra: 1,
            imm: 0x10,
        },
        mem: (0x20, &[0xA5]),
        gprs: &[(1, 0x10), (3, ALL_ONES)],
        fprs: &[],
        expect: &[LoadExpect::Gpr(3, 0xA5)],
        ra_after: None,
        note: "zero-extends over an all-ones RT",
    },
    LoadCase {
        name: "lbzu",
        insn: PpuInstruction::Lbzu {
            rt: 3,
            ra: 1,
            imm: 1,
        },
        mem: (0x11, &[0x7E]),
        gprs: &[(1, 0x10)],
        fprs: &[],
        expect: &[LoadExpect::Gpr(3, 0x7E)],
        ra_after: Some((1, 0x11)),
        note: "",
    },
    LoadCase {
        name: "lbzux",
        insn: PpuInstruction::Lbzux {
            rt: 3,
            ra: 4,
            rb: 5,
        },
        mem: (0x21, &[0x99]),
        gprs: &[(4, 0x10), (5, 0x11)],
        fprs: &[],
        expect: &[LoadExpect::Gpr(3, 0x99)],
        ra_after: Some((4, 0x21)),
        note: "",
    },
    LoadCase {
        name: "lbzx",
        insn: PpuInstruction::Lbzx {
            rt: 3,
            ra: 1,
            rb: 2,
        },
        mem: (0x30, &[0x42]),
        gprs: &[(1, 0x10), (2, 0x20), (3, ALL_ONES)],
        fprs: &[],
        expect: &[LoadExpect::Gpr(3, 0x42)],
        ra_after: None,
        note: "zero-extends over an all-ones RT",
    },
    LoadCase {
        name: "ld",
        insn: PpuInstruction::Ld {
            rt: 3,
            ra: 1,
            imm: 0,
        },
        mem: (0x10, &0x0123_4567_89AB_CDEFu64.to_be_bytes()),
        gprs: &[(1, 0x10)],
        fprs: &[],
        expect: &[LoadExpect::Gpr(3, 0x0123_4567_89AB_CDEF)],
        ra_after: None,
        note: "big-endian doubleword",
    },
    LoadCase {
        name: "ldu",
        insn: PpuInstruction::Ldu {
            rt: 7,
            ra: 4,
            imm: -8,
        },
        mem: (0x1018, &0xDEAD_BEEF_CAFE_BABEu64.to_be_bytes()),
        gprs: &[(4, 0x1020)],
        fprs: &[],
        expect: &[LoadExpect::Gpr(7, 0xDEAD_BEEF_CAFE_BABE)],
        ra_after: Some((4, 0x1018)),
        note: "negative displacement; RA receives EA = 0x1020 - 8",
    },
    LoadCase {
        name: "ldux",
        insn: PpuInstruction::Ldux {
            rt: 3,
            ra: 4,
            rb: 5,
        },
        mem: (0x18, &0xDEAD_BEEF_CAFE_BABEu64.to_be_bytes()),
        gprs: &[(4, 0x10), (5, 0x8)],
        fprs: &[],
        expect: &[LoadExpect::Gpr(3, 0xDEAD_BEEF_CAFE_BABE)],
        ra_after: Some((4, 0x18)),
        note: "",
    },
    LoadCase {
        name: "ldx",
        insn: PpuInstruction::Ldx {
            rt: 3,
            ra: 0,
            rb: 2,
        },
        mem: (0x18, &0xCAFE_F00D_DEAD_BEEFu64.to_be_bytes()),
        gprs: &[(0, 0xDEAD), (2, 0x18)],
        fprs: &[],
        expect: &[LoadExpect::Gpr(3, 0xCAFE_F00D_DEAD_BEEF)],
        ra_after: None,
        note: "RA=0 is a literal 0 base, so the 0xDEAD in r0 is ignored",
    },
    LoadCase {
        name: "lha",
        insn: PpuInstruction::Lha {
            rt: 3,
            ra: 1,
            imm: 2,
        },
        mem: (0x1002, &0xFF80u16.to_be_bytes()),
        gprs: &[(1, 0x1000)],
        fprs: &[],
        expect: &[LoadExpect::Gpr(3, 0xFFFF_FFFF_FFFF_FF80)],
        ra_after: None,
        note: "0xFF80 is -128 as i16; lha sign-extends to the full GPR width",
    },
    LoadCase {
        name: "lhau",
        insn: PpuInstruction::Lhau {
            rt: 3,
            ra: 1,
            imm: 2,
        },
        mem: (0x12, &0x8000u16.to_be_bytes()),
        gprs: &[(1, 0x10)],
        fprs: &[],
        expect: &[LoadExpect::Gpr(3, 0xFFFF_FFFF_FFFF_8000)],
        ra_after: Some((1, 0x12)),
        note: "0x8000 is i16::MIN, sign-extended",
    },
    LoadCase {
        name: "lhaux",
        insn: PpuInstruction::Lhaux {
            rt: 3,
            ra: 4,
            rb: 5,
        },
        mem: (0x20, &0xFFFFu16.to_be_bytes()),
        gprs: &[(4, 0x10), (5, 0x10)],
        fprs: &[],
        expect: &[LoadExpect::Gpr(3, ALL_ONES)],
        ra_after: Some((4, 0x20)),
        note: "0xFFFF is -1 as i16, sign-extended",
    },
    LoadCase {
        name: "lhax",
        insn: PpuInstruction::Lhax {
            rt: 3,
            ra: 1,
            rb: 2,
        },
        mem: (0x20, &0xFF80u16.to_be_bytes()),
        gprs: &[(1, 0x10), (2, 0x10)],
        fprs: &[],
        expect: &[LoadExpect::Gpr(3, 0xFFFF_FFFF_FFFF_FF80)],
        ra_after: None,
        note: "0xFF80 is -128 as i16, sign-extended",
    },
    LoadCase {
        name: "lhz",
        insn: PpuInstruction::Lhz {
            rt: 3,
            ra: 1,
            imm: 0,
        },
        mem: (0x10, &[0xBE, 0xEF]),
        gprs: &[(1, 0x10), (3, ALL_ONES)],
        fprs: &[],
        expect: &[LoadExpect::Gpr(3, 0xBEEF)],
        ra_after: None,
        note: "big-endian; zero-extends over an all-ones RT",
    },
    LoadCase {
        name: "lhzu",
        insn: PpuInstruction::Lhzu {
            rt: 3,
            ra: 4,
            imm: 0x10,
        },
        mem: (0x1010, &0xBEEFu16.to_be_bytes()),
        gprs: &[(4, 0x1000)],
        fprs: &[],
        expect: &[LoadExpect::Gpr(3, 0xBEEF)],
        ra_after: Some((4, 0x1010)),
        note: "",
    },
    LoadCase {
        name: "lhzux",
        insn: PpuInstruction::Lhzux {
            rt: 3,
            ra: 4,
            rb: 5,
        },
        mem: (0x20, &0xC0DEu16.to_be_bytes()),
        gprs: &[(4, 0x10), (5, 0x10)],
        fprs: &[],
        expect: &[LoadExpect::Gpr(3, 0xC0DE)],
        ra_after: Some((4, 0x20)),
        note: "",
    },
    LoadCase {
        name: "lhzx",
        insn: PpuInstruction::Lhzx {
            rt: 3,
            ra: 1,
            rb: 2,
        },
        mem: (0x20, &0xABCDu16.to_be_bytes()),
        gprs: &[(1, 0x10), (2, 0x10)],
        fprs: &[],
        expect: &[LoadExpect::Gpr(3, 0xABCD)],
        ra_after: None,
        note: "",
    },
    LoadCase {
        name: "lmw",
        insn: PpuInstruction::Lmw {
            rt: 29,
            ra: 1,
            imm: 0,
        },
        mem: (
            0x10,
            &[
                0xAA, 0xBB, 0x00, 0x00, 0xAA, 0xBB, 0x00, 0x01, 0xAA, 0xBB, 0x00, 0x02,
            ],
        ),
        gprs: &[(1, 0x10)],
        fprs: &[],
        expect: &[
            LoadExpect::Gpr(29, 0xAABB_0000),
            LoadExpect::Gpr(30, 0xAABB_0001),
            LoadExpect::Gpr(31, 0xAABB_0002),
        ],
        ra_after: None,
        note: "RT=29 loads consecutive words into r29, r30 and r31",
    },
    LoadCase {
        name: "lwa",
        insn: PpuInstruction::Lwa {
            rt: 3,
            ra: 1,
            imm: 4,
        },
        mem: (0x1004, &0xFFFF_FFFEu32.to_be_bytes()),
        gprs: &[(1, 0x1000)],
        fprs: &[],
        expect: &[LoadExpect::Gpr(3, 0xFFFF_FFFF_FFFF_FFFE)],
        ra_after: None,
        note: "-2 as i32 sign-extends; a zero-extending lwz gives 0x0000_0000_FFFF_FFFE",
    },
    LoadCase {
        name: "lwaux",
        insn: PpuInstruction::Lwaux {
            rt: 3,
            ra: 4,
            rb: 5,
        },
        mem: (0x20, &0x8000_0000u32.to_be_bytes()),
        gprs: &[(4, 0x10), (5, 0x10)],
        fprs: &[],
        expect: &[LoadExpect::Gpr(3, 0xFFFF_FFFF_8000_0000)],
        ra_after: Some((4, 0x20)),
        note: "0x8000_0000 is i32::MIN, sign-extended",
    },
    LoadCase {
        name: "lwax",
        insn: PpuInstruction::Lwax {
            rt: 3,
            ra: 1,
            rb: 2,
        },
        mem: (0x20, &0xFFFF_FFFEu32.to_be_bytes()),
        gprs: &[(1, 0x10), (2, 0x10)],
        fprs: &[],
        expect: &[LoadExpect::Gpr(3, 0xFFFF_FFFF_FFFF_FFFE)],
        ra_after: None,
        note: "-2 as i32, sign-extended",
    },
    LoadCase {
        name: "lwz",
        insn: PpuInstruction::Lwz {
            rt: 3,
            ra: 1,
            imm: 8,
        },
        mem: (0x1008, &0xDEAD_BEEFu32.to_be_bytes()),
        gprs: &[(1, 0x1000)],
        fprs: &[],
        expect: &[LoadExpect::Gpr(3, 0xDEAD_BEEF)],
        ra_after: None,
        note: "",
    },
    LoadCase {
        name: "lwzu",
        insn: PpuInstruction::Lwzu {
            rt: 3,
            ra: 1,
            imm: 4,
        },
        mem: (0x14, &0xDEAD_BEEFu32.to_be_bytes()),
        gprs: &[(1, 0x10)],
        fprs: &[],
        expect: &[LoadExpect::Gpr(3, 0xDEAD_BEEF)],
        ra_after: Some((1, 0x14)),
        note: "",
    },
    LoadCase {
        name: "lwzux",
        insn: PpuInstruction::Lwzux {
            rt: 3,
            ra: 4,
            rb: 5,
        },
        mem: (0x20, &0xDEAD_BEEFu32.to_be_bytes()),
        gprs: &[(4, 0x10), (5, 0x10)],
        fprs: &[],
        expect: &[LoadExpect::Gpr(3, 0xDEAD_BEEF)],
        ra_after: Some((4, 0x20)),
        note: "",
    },
    LoadCase {
        name: "lwzx",
        insn: PpuInstruction::Lwzx {
            rt: 3,
            ra: 1,
            rb: 2,
        },
        mem: (0x20, &0xCAFE_BABEu32.to_be_bytes()),
        gprs: &[(1, 0x10), (2, 0x10)],
        fprs: &[],
        expect: &[LoadExpect::Gpr(3, 0xCAFE_BABE)],
        ra_after: None,
        note: "",
    },
];

#[test]
fn load_case_table_is_sorted_by_name() {
    for pair in LOAD_CASES.windows(2) {
        assert!(
            pair[0].name < pair[1].name,
            "row {} must sort before row {}",
            pair[0].name,
            pair[1].name
        );
    }
}

#[test]
fn each_load_case_writes_its_targets_and_updates_ra() {
    run_load_cases(LOAD_CASES);
}

#[test]
fn a_load_straddling_a_plain_view_and_a_reserved_view_reads_both_and_logs_the_reserved_piece() {
    use cellgov_mem::{ByteRange, GuestAddr, GuestMemory, PageSize, Region, RegionAccess};
    let mut mem = GuestMemory::from_regions(vec![
        Region::new(0, 0x1_0000, "flat", PageSize::Page64K),
        Region::with_access(
            0x1_0000,
            0x1000,
            "rsx",
            PageSize::Page64K,
            RegionAccess::ReservedZeroReadable,
        ),
    ])
    .unwrap();
    let low = ByteRange::new(GuestAddr::new(0xFFFC), 4).unwrap();
    mem.apply_commit(low, &[0x11, 0x22, 0x33, 0x44]).unwrap();
    let views: Vec<cellgov_mem::RegionView<'_>> = mem.region_views().collect();
    let mut s = PpuState::new();
    s.set_gpr(1, 0xFFFC);
    s.set_gpr(3, 0xDEAD_BEEF);
    let mut effects = Vec::new();
    let mut store_buf = StoreBuffer::new();
    // Bytes 0xFFFC..0x1_0004 cross the region boundary: the low four
    // come from the plain view, the high four from the zero-readable one.
    let v = execute(
        &PpuInstruction::Ld {
            rt: 3,
            ra: 1,
            imm: 0,
        },
        &mut s,
        UnitId::new(0),
        &views,
        &mut effects,
        &mut store_buf,
    );
    assert_eq!(v, ExecuteVerdict::Continue);
    assert_eq!(s.gpr[3], 0x1122_3344_0000_0000);
    let reads = mem.drain_provisional_reads();
    assert_eq!(reads.len(), 1, "{reads:?}");
    assert_eq!(
        (reads[0].addr, reads[0].len, reads[0].hits),
        (0x1_0000, 4, 1),
        "only the reserved piece is a provisional read"
    );
}

#[test]
fn lwa_sign_extends_through_store_buffer_forward() {
    // stw then lwa from same EA: forwards through StoreBuffer,
    // exercises size-aware sign extension (sub-8-byte forwards
    // leave high u64 bits zero, so naive i64 cast would mis-sign).
    let mut s = PpuState::new();
    s.set_gpr(1, 0x1000);
    s.set_gpr(5, 0xFFFF_FFFE);
    let mut effects = Vec::new();
    let mut store_buf = StoreBuffer::new();
    let region_views = [cellgov_mem::RegionView::plain(0, &[0u8; 0x2000])];
    let v_stw = execute(
        &PpuInstruction::Stw {
            rs: 5,
            ra: 1,
            imm: 0,
        },
        &mut s,
        UnitId::new(0),
        &region_views,
        &mut effects,
        &mut store_buf,
    );
    assert_eq!(v_stw, ExecuteVerdict::Continue);
    let v_lwa = execute(
        &PpuInstruction::Lwa {
            rt: 3,
            ra: 1,
            imm: 0,
        },
        &mut s,
        UnitId::new(0),
        &region_views,
        &mut effects,
        &mut store_buf,
    );
    assert_eq!(v_lwa, ExecuteVerdict::Continue);
    assert_eq!(s.gpr[3], 0xFFFF_FFFF_FFFF_FFFE);
    assert_eq!(s.gpr[3] as i64, -2);
}

#[test]
fn lha_sign_extends_through_store_buffer_forward() {
    let mut s = PpuState::new();
    s.set_gpr(1, 0x1000);
    s.set_gpr(5, 0xFF80);
    let mut effects = Vec::new();
    let mut store_buf = StoreBuffer::new();
    let region_views = [cellgov_mem::RegionView::plain(0, &[0u8; 0x2000])];
    let v_sth = execute(
        &PpuInstruction::Sth {
            rs: 5,
            ra: 1,
            imm: 0,
        },
        &mut s,
        UnitId::new(0),
        &region_views,
        &mut effects,
        &mut store_buf,
    );
    assert_eq!(v_sth, ExecuteVerdict::Continue);
    let v_lha = execute(
        &PpuInstruction::Lha {
            rt: 3,
            ra: 1,
            imm: 0,
        },
        &mut s,
        UnitId::new(0),
        &region_views,
        &mut effects,
        &mut store_buf,
    );
    assert_eq!(v_lha, ExecuteVerdict::Continue);
    assert_eq!(s.gpr[3] as i64, -128);
}

#[test]
fn every_load_width_reads_its_own_span_zero_and_sign_extended() {
    use crate::exec::memory_helpers::{load_se, load_ze, LoadPort, Width};
    let mut mem = vec![0u8; 0x100];
    mem[0x10..0x18].copy_from_slice(&0xF1F2_F3F4_F5F6_F7F8u64.to_be_bytes());
    let views = [cellgov_mem::RegionView::plain(0, &mem)];
    let store_buf = StoreBuffer::new();
    let mut effects = Vec::new();
    let mut port = LoadPort::new(&views, &store_buf, &mut effects, uid());
    for (width, ze, se) in [
        (Width::B1, 0xF1u64, 0xFFFF_FFFF_FFFF_FFF1u64),
        (Width::B2, 0xF1F2, 0xFFFF_FFFF_FFFF_F1F2),
        (Width::B4, 0xF1F2_F3F4, 0xFFFF_FFFF_F1F2_F3F4),
        (Width::B8, 0xF1F2_F3F4_F5F6_F7F8, 0xF1F2_F3F4_F5F6_F7F8),
    ] {
        assert_eq!(
            width.bytes() as u64,
            ze.to_be_bytes().iter().skip_while(|b| **b == 0).count() as u64
        );
        assert_eq!(load_ze(&mut port, 0x10, width), Ok(ze), "{width:?}");
        assert_eq!(load_se(&mut port, 0x10, width), Ok(se), "{width:?}");
    }
}
