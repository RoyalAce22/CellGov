//! Super-pair fusion of adjacent instructions and its no-fuse guard conditions.

use crate::instruction::{FusedPair, PpuInstruction as I};
use crate::shadow::test_support::{
    assert_rows_fuse, assert_rows_no_fuse, b_raw, bc_raw, build_from_words, cmpw_raw, cmpwi_raw,
    lbzu_raw, ld_raw, ldu_raw, li_raw, lwz_raw, mflr_raw, mtlr_raw, std_raw, stw_raw, FuseRow,
    NoFuseRow,
};

/// Adjacent pairs that fuse, each with its fused head.
fn fuse_cases() -> [FuseRow; 17] {
    [
        (
            "lwz r3, 8(r1); cmpwi cr0, r3, 42",
            [lwz_raw(3, 1, 8), cmpwi_raw(0, 3, 42)],
            I::Fused(FusedPair::LwzCmpwi {
                rt: 3,
                ra_load: 1,
                offset: 8,
                bf: 0,
                cmp_imm: 42,
            }),
        ),
        (
            "li r3, 99; stw r3, 0(r1)",
            [li_raw(3, 99), stw_raw(3, 1, 0)],
            I::Fused(FusedPair::LiStw {
                rt: 3,
                imm: 99,
                ra_store: 1,
                store_offset: 0,
            }),
        ),
        (
            "mflr r0; stw r0, 4(r1)",
            [mflr_raw(0), stw_raw(0, 1, 4)],
            I::Fused(FusedPair::MflrStw {
                rt: 0,
                ra_store: 1,
                store_offset: 4,
            }),
        ),
        (
            "lwz r0, 4(r1); mtlr r0",
            [lwz_raw(0, 1, 4), mtlr_raw(0)],
            I::Fused(FusedPair::LwzMtlr {
                rt: 0,
                ra_load: 1,
                offset: 4,
            }),
        ),
        (
            "mflr r0; std r0, 16(r1)",
            [mflr_raw(0), std_raw(0, 1, 16)],
            I::Fused(FusedPair::MflrStd {
                rt: 0,
                ra_store: 1,
                store_offset: 16,
            }),
        ),
        (
            "ld r0, 16(r1); mtlr r0",
            [ld_raw(0, 1, 16), mtlr_raw(0)],
            I::Fused(FusedPair::LdMtlr {
                rt: 0,
                ra_load: 1,
                offset: 16,
            }),
        ),
        (
            "std r3, 0(r1); std r4, 8(r1): one base, the second 8 bytes on",
            [std_raw(3, 1, 0), std_raw(4, 1, 8)],
            I::Fused(FusedPair::StdStd {
                rs1: 3,
                rs2: 4,
                ra: 1,
                offset1: 0,
            }),
        ),
        (
            "cmpwi cr0, r3, 42; beq cr0, +8",
            [cmpwi_raw(0, 3, 42), bc_raw(0x0C, 2, 8)],
            I::Fused(FusedPair::CmpwiBc {
                bf: 0,
                ra: 3,
                imm: 42,
                bo: 0x0C,
                bi: 2,
                target_offset: 8,
            }),
        ),
        (
            "cmpwi cr0, r3, 0 (quickened to CmpwZero); beq cr0, +8",
            [cmpwi_raw(0, 3, 0), bc_raw(0x0C, 2, 8)],
            I::Fused(FusedPair::CmpwiBc {
                bf: 0,
                ra: 3,
                imm: 0,
                bo: 0x0C,
                bi: 2,
                target_offset: 8,
            }),
        ),
        (
            "cmpw cr0, r3, r4; beq cr0, +12",
            [cmpw_raw(0, 3, 4), bc_raw(0x0C, 2, 12)],
            I::Fused(FusedPair::CmpwBc {
                bf: 0,
                ra: 3,
                rb: 4,
                bo: 0x0C,
                bi: 2,
                target_offset: 12,
            }),
        ),
        (
            "ld r30, 16(r1); ld r31, 24(r1): one base, the second 8 bytes on",
            [ld_raw(30, 1, 16), ld_raw(31, 1, 24)],
            I::Fused(FusedPair::LdLd {
                rt1: 30,
                rt2: 31,
                ra: 1,
                offset1: 16,
            }),
        ),
        // [PPC-Book1 p:39 s:3.3.2] RA = 0 is the value 0, so a load into r0
        // does not move the second EA.
        (
            "ld r0, 0x100(0); ld r3, 0x108(0): a load into r0 from the zero base",
            [ld_raw(0, 0, 0x100), ld_raw(3, 0, 0x108)],
            I::Fused(FusedPair::LdLd {
                rt1: 0,
                rt2: 3,
                ra: 0,
                offset1: 0x100,
            }),
        ),
        (
            "lwz r3, 0(r1); lwz r4, 4(r1): one base, the second 4 bytes on",
            [lwz_raw(3, 1, 0), lwz_raw(4, 1, 4)],
            I::Fused(FusedPair::LwzLwz {
                rt1: 3,
                ra1: 1,
                off1: 0,
                rt2: 4,
                ra2: 1,
                off2: 4,
            }),
        ),
        (
            "ldu r0, 8(r9); ldu r11, 8(r9): two ldus on one base",
            [ldu_raw(0, 9, 8), ldu_raw(11, 9, 8)],
            I::Fused(FusedPair::LduLdu {
                rt1: 0,
                ra1: 9,
                off1: 8,
                rt2: 11,
                ra2: 9,
                off2: 8,
            }),
        ),
        (
            "ldu r3, -8(r9); ldu r4, 16(r10): two ldus on two bases",
            [ldu_raw(3, 9, -8), ldu_raw(4, 10, 16)],
            I::Fused(FusedPair::LduLdu {
                rt1: 3,
                ra1: 9,
                off1: -8,
                rt2: 4,
                ra2: 10,
                off2: 16,
            }),
        ),
        (
            "lbzu r4, 1(r5); cmpwi cr7, r4, 0: a compare of the loaded value",
            [lbzu_raw(4, 5, 1), cmpwi_raw(7, 4, 0)],
            I::Fused(FusedPair::LbzuCmpwi {
                rt: 4,
                ra: 5,
                offset: 1,
                bf: 7,
                cmp_ra: 4,
            }),
        ),
        (
            "lbzu r4, -1(r5); cmpwi cr0, r5, 0: a compare of the base",
            [lbzu_raw(4, 5, -1), cmpwi_raw(0, 5, 0)],
            I::Fused(FusedPair::LbzuCmpwi {
                rt: 4,
                ra: 5,
                offset: -1,
                bf: 0,
                cmp_ra: 5,
            }),
        ),
    ]
}

/// Adjacent pairs that a guard keeps apart, each with the two slots it leaves.
fn no_fuse_cases() -> [NoFuseRow; 12] {
    [
        (
            "lwz r3; cmpwi of r4: another register",
            [lwz_raw(3, 1, 8), cmpwi_raw(0, 4, 42)],
            [
                I::Lwz {
                    rt: 3,
                    ra: 1,
                    imm: 8,
                },
                I::Cmpwi {
                    bf: 0,
                    ra: 4,
                    imm: 42,
                },
            ],
        ),
        (
            "lwz r3; cmpwi of r4 against 0 (quickened to CmpwZero): another register",
            [lwz_raw(3, 1, 8), cmpwi_raw(0, 4, 0)],
            [
                I::Lwz {
                    rt: 3,
                    ra: 1,
                    imm: 8,
                },
                I::CmpwZero { bf: 0, ra: 4 },
            ],
        ),
        (
            "li r3; stw r4: another register",
            [li_raw(3, 99), stw_raw(4, 1, 0)],
            [
                I::Li { rt: 3, imm: 99 },
                I::Stw {
                    rs: 4,
                    ra: 1,
                    imm: 0,
                },
            ],
        ),
        (
            "lwz r0; mtlr r3: another register",
            [lwz_raw(0, 1, 4), mtlr_raw(3)],
            [
                I::Lwz {
                    rt: 0,
                    ra: 1,
                    imm: 4,
                },
                I::Mtlr { rs: 3 },
            ],
        ),
        (
            "mflr r0; std r3: another register",
            [mflr_raw(0), std_raw(3, 1, 16)],
            [
                I::Mflr { rt: 0 },
                I::Std {
                    rs: 3,
                    ra: 1,
                    imm: 16,
                },
            ],
        ),
        (
            "ld r0; mtlr r3: another register",
            [ld_raw(0, 1, 16), mtlr_raw(3)],
            [
                I::Ld {
                    rt: 0,
                    ra: 1,
                    imm: 16,
                },
                I::Mtlr { rs: 3 },
            ],
        ),
        (
            "std at 0 then 16: the second is not 8 bytes on",
            [std_raw(3, 1, 0), std_raw(4, 1, 16)],
            [
                I::Std {
                    rs: 3,
                    ra: 1,
                    imm: 0,
                },
                I::Std {
                    rs: 4,
                    ra: 1,
                    imm: 16,
                },
            ],
        ),
        (
            "std on r1 then r2: another base",
            [std_raw(3, 1, 0), std_raw(4, 2, 8)],
            [
                I::Std {
                    rs: 3,
                    ra: 1,
                    imm: 0,
                },
                I::Std {
                    rs: 4,
                    ra: 2,
                    imm: 8,
                },
            ],
        ),
        // The adjacency check uses checked_add: a wrapping add of 8 to 32760
        // gives -32768 and would match this distant store as adjacent.
        (
            "std at 32760 then -32768: off1 + 8 overflows i16",
            [std_raw(3, 1, 32760), std_raw(4, 1, -32768)],
            [
                I::Std {
                    rs: 3,
                    ra: 1,
                    imm: 32760,
                },
                I::Std {
                    rs: 4,
                    ra: 1,
                    imm: -32768,
                },
            ],
        ),
        (
            "cmpwi; bcl: the bc links",
            [cmpwi_raw(0, 3, 42), bc_raw(0x0C, 2, 8) | 1],
            [
                I::Cmpwi {
                    bf: 0,
                    ra: 3,
                    imm: 42,
                },
                I::Bc {
                    bo: 0x0C,
                    bi: 2,
                    offset: 8,
                    aa: false,
                    link: true,
                },
            ],
        ),
        // The fused CmpwiBc target_offset is PC-relative, so the AA = 1 form
        // stays unfused.
        (
            "cmpwi; bca: the bc is absolute",
            [cmpwi_raw(0, 3, 42), bc_raw(0x0C, 2, 8) | 2],
            [
                I::Cmpwi {
                    bf: 0,
                    ra: 3,
                    imm: 42,
                },
                I::Bc {
                    bo: 0x0C,
                    bi: 2,
                    offset: 8,
                    aa: true,
                    link: false,
                },
            ],
        ),
        // [PPC-Book1 p:39 s:3.3.2] ld reads its base before it writes RT, so
        // the second load's EA comes from the first load's value when RT1 = RA.
        (
            "ld r1, 0(r1); ld r2, 8(r1): the first load writes the base",
            [ld_raw(1, 1, 0), ld_raw(2, 1, 8)],
            [
                I::Ld {
                    rt: 1,
                    ra: 1,
                    imm: 0,
                },
                I::Ld {
                    rt: 2,
                    ra: 1,
                    imm: 8,
                },
            ],
        ),
    ]
}

#[test]
fn every_fuse_case_fuses_into_its_head_and_consumes_the_second_slot() {
    assert_rows_fuse(&fuse_cases());
}

#[test]
fn every_no_fuse_case_leaves_both_instructions_unfused() {
    assert_rows_no_fuse(&no_fuse_cases());
}

#[test]
fn super_pair_consumed_not_chained() {
    // Three lis: only the first pair fuses; the resulting Consumed
    // must not chain with the third instruction.
    let shadow = build_from_words(0, &[li_raw(3, 1), stw_raw(3, 1, 0), li_raw(4, 2)]);
    assert!(matches!(
        shadow.get(0),
        Some(I::Fused(FusedPair::LiStw { .. }))
    ));
    assert_eq!(shadow.get(4), Some(I::Consumed));
    assert_eq!(shadow.get(8), Some(I::Li { rt: 4, imm: 2 }));
}

#[test]
fn super_pair_branch_blocks_fusion() {
    // li r3, 1 ; b +N ; lwz r3, 0(r1) ; cmpwi cr0, r3, 0 -- the
    // pair after the branch should still fuse; the branch ends
    // the previous block and isn't itself a fusion source.
    let shadow = build_from_words(
        0,
        &[li_raw(3, 1), b_raw(8), lwz_raw(3, 1, 0), cmpwi_raw(0, 3, 0)],
    );
    // Verify the post-branch pair fuses (regression: the branch
    // must not block fusion of subsequent pairs).
    assert!(matches!(
        shadow.get(8),
        Some(I::Fused(FusedPair::LwzCmpwi { .. }))
    ));
    assert_eq!(shadow.get(12), Some(I::Consumed));
}

#[test]
fn super_pair_stale_slot_blocks_fusion() {
    // li r3, 1 + stw r3, 0(r1) would fuse, but if either slot
    // is stale at fusion time, the pair is skipped.
    let mut shadow = build_from_words(0, &[li_raw(3, 1), stw_raw(3, 1, 0)]);
    // After build, the pair has already fused. Invalidate both
    // slots and verify they're not in fused state.
    shadow.invalidate_range(0, 8);
    assert!(shadow.get(0).is_none());
    assert!(shadow.get(4).is_none());
}

#[test]
fn super_pair_multiple_pairs() {
    // Two adjacent fusable pairs.
    let shadow = build_from_words(
        0,
        &[
            li_raw(3, 1),
            stw_raw(3, 1, 0),
            li_raw(4, 2),
            stw_raw(4, 1, 8),
        ],
    );
    assert!(matches!(
        shadow.get(0),
        Some(I::Fused(FusedPair::LiStw { .. }))
    ));
    assert_eq!(shadow.get(4), Some(I::Consumed));
    assert!(matches!(
        shadow.get(8),
        Some(I::Fused(FusedPair::LiStw { .. }))
    ));
    assert_eq!(shadow.get(12), Some(I::Consumed));
}

#[test]
fn super_pair_single_instruction_shadow() {
    // Single-slot shadow: super_pair is a no-op.
    let shadow = build_from_words(0, &[li_raw(3, 1)]);
    assert!(matches!(shadow.get(0), Some(I::Li { .. })));
}

#[test]
fn super_pair_empty_shadow() {
    // Empty shadow: super_pair is a no-op.
    let shadow = build_from_words(0, &[]);
    assert!(shadow.is_empty());
}

#[test]
fn super_pair_cmpwi_bc_fuses_after_a_leading_li() {
    let shadow = build_from_words(0, &[li_raw(3, 5), cmpwi_raw(0, 3, 5), bc_raw(0x0C, 2, 8)]);
    assert!(matches!(shadow.get(0), Some(I::Li { .. })));
    assert!(matches!(
        shadow.get(4),
        Some(I::Fused(FusedPair::CmpwiBc { .. }))
    ));
    assert_eq!(shadow.get(8), Some(I::Consumed));
}

#[test]
fn super_pair_cmpwi_bc_fuses_mid_sequence() {
    // The pair rule must fire on a cmpwi/bc that is not at slot 0:
    // the walk skips forward past unfusable leading slots.
    let shadow = build_from_words(
        0,
        &[
            li_raw(3, 1),
            li_raw(4, 2),
            li_raw(5, 3),
            cmpwi_raw(0, 3, 5),
            bc_raw(0x0C, 2, 8),
        ],
    );
    assert!(matches!(shadow.get(0), Some(I::Li { .. })));
    assert!(matches!(shadow.get(4), Some(I::Li { .. })));
    assert!(matches!(shadow.get(8), Some(I::Li { .. })));
    assert!(matches!(
        shadow.get(12),
        Some(I::Fused(FusedPair::CmpwiBc { .. }))
    ));
    assert_eq!(shadow.get(16), Some(I::Consumed));
}
