//! Rc=1 forms of the integer ALU instructions: each records CR0 from its result.

use crate::exec::exec_runner::ExecRow;
use crate::instruction::PpuInstruction;

/// An Rc=1 row: the CR0 nibble that it records, and an optional result register value.
#[derive(Debug, Clone, Copy)]
struct RcRow<'a> {
    row: ExecRow<'a>,
    result: Option<(usize, u64)>,
    cr0: u8,
}

impl<'a> RcRow<'a> {
    const fn records(row: ExecRow<'a>, cr0: u8) -> Self {
        Self {
            row,
            result: None,
            cr0,
        }
    }

    const fn holding(self, reg: usize, value: u64) -> Self {
        Self {
            result: Some((reg, value)),
            ..self
        }
    }
}

const LT: u8 = 0b1000;
const GT: u8 = 0b0100;
const EQ: u8 = 0b0010;

/// [PPC-Book1 p:50 s:3.3.7] an X-form or XO-form instruction with Rc=1 sets CR0 LT, GT and
/// EQ by a signed comparison of the 64-bit result with zero (in 64-bit mode), and SO from XER[SO].
const RC_ROWS: &[RcRow<'static>] = &[
    // -- Add / subtract family --
    RcRow::records(
        ExecRow::new(
            "add_dot_sets_cr0_eq_when_result_is_zero",
            PpuInstruction::Add {
                rt: 5,
                ra: 3,
                rb: 4,
                oe: false,
                rc: true,
            },
            &[(3, 1), (4, (-1i64) as u64)],
        ),
        EQ,
    )
    .holding(5, 0),
    RcRow::records(
        ExecRow::new(
            "add_dot_sets_cr0_lt_when_result_is_negative",
            PpuInstruction::Add {
                rt: 5,
                ra: 3,
                rb: 4,
                oe: false,
                rc: true,
            },
            &[(3, 1), (4, (-2i64) as u64)],
        ),
        LT,
    ),
    RcRow::records(
        ExecRow::new(
            "subf_dot_sets_cr0_lt_on_negative_result",
            PpuInstruction::Subf {
                rt: 5,
                ra: 3,
                rb: 4,
                oe: false,
                rc: true,
            },
            &[(3, 5), (4, 2)],
        ),
        LT,
    ),
    RcRow::records(
        ExecRow::new(
            "subfc_dot_sets_cr0_eq_on_zero_result",
            PpuInstruction::Subfc {
                rt: 5,
                ra: 3,
                rb: 4,
                oe: false,
                rc: true,
            },
            &[(3, 7), (4, 7)],
        ),
        EQ,
    ),
    RcRow::records(
        ExecRow::new(
            "subfe_dot_sets_cr0_lt_on_negative_result",
            PpuInstruction::Subfe {
                rt: 5,
                ra: 3,
                rb: 4,
                oe: false,
                rc: true,
            },
            &[(3, 10), (4, 3)],
        )
        .with_ca(true),
        LT,
    ),
    RcRow::records(
        ExecRow::new(
            "neg_dot_sets_cr0_lt_on_negative_result",
            PpuInstruction::Neg {
                rt: 5,
                ra: 3,
                oe: false,
                rc: true,
            },
            &[(3, 5)],
        ),
        LT,
    ),
    RcRow::records(
        ExecRow::new(
            "adde_dot_sets_cr0_eq_on_zero",
            PpuInstruction::Adde {
                rt: 5,
                ra: 3,
                rb: 4,
                oe: false,
                rc: true,
            },
            &[(3, u64::MAX), (4, 0)],
        )
        .with_ca(true),
        EQ,
    ),
    RcRow::records(
        ExecRow::new(
            "addze_dot_sets_cr0_gt_on_positive",
            PpuInstruction::Addze {
                rt: 5,
                ra: 3,
                oe: false,
                rc: true,
            },
            &[(3, 41)],
        )
        .with_ca(true),
        GT,
    ),
    RcRow::records(
        ExecRow::new(
            "addme_dot_sets_cr0_lt_on_negative",
            PpuInstruction::Addme {
                rt: 5,
                ra: 3,
                oe: false,
                rc: true,
            },
            &[(3, 0)],
        ),
        LT,
    ),
    RcRow::records(
        ExecRow::new(
            "subfze_dot_sets_cr0_lt_on_negative_result",
            PpuInstruction::Subfze {
                rt: 5,
                ra: 3,
                oe: false,
                rc: true,
            },
            &[(3, 0)],
        ),
        LT,
    ),
    RcRow::records(
        ExecRow::new(
            "subfme_dot_sets_cr0_lt_on_negative_result",
            PpuInstruction::Subfme {
                rt: 5,
                ra: 3,
                oe: false,
                rc: true,
            },
            &[(3, 0)],
        ),
        LT,
    ),
    // -- Logical, count-leading-zeros and sign-extension family --
    // `or. rA,rS,rS` records CR0, so it must not quicken to `mr`, which has no Rc form.
    RcRow::records(
        ExecRow::new(
            "or_dot_sets_cr0_without_touching_result",
            PpuInstruction::Or {
                ra: 3,
                rs: 4,
                rb: 4,
                rc: true,
            },
            &[(4, (-5i64) as u64)],
        ),
        LT,
    )
    .holding(3, (-5i64) as u64),
    RcRow::records(
        ExecRow::new(
            "and_dot_sets_cr0_eq_on_zero",
            PpuInstruction::And {
                ra: 5,
                rs: 3,
                rb: 4,
                rc: true,
            },
            &[(3, 0xFF00), (4, 0x00FF)],
        ),
        EQ,
    )
    .holding(5, 0),
    RcRow::records(
        ExecRow::new(
            "cntlzd_dot_sets_cr0_gt_when_value_nonzero",
            PpuInstruction::Cntlzd {
                ra: 5,
                rs: 3,
                rc: true,
            },
            &[(3, 1u64 << 40)],
        ),
        GT,
    )
    .holding(5, 23),
    // andis. masks RS with (UI << 16).
    RcRow::records(
        ExecRow::new(
            "andis_dot_shifts_immediate_left_16",
            PpuInstruction::AndisDot {
                ra: 4,
                rs: 3,
                imm: 0x0F,
            },
            &[(3, 0x00FF_00FF)],
        ),
        GT,
    )
    .holding(4, 0x000F_0000),
    RcRow::records(
        ExecRow::new(
            "andis_dot_zero_result_sets_eq",
            PpuInstruction::AndisDot {
                ra: 4,
                rs: 3,
                imm: 0x0F,
            },
            &[(3, 0x0000_FFFF)],
        ),
        EQ,
    )
    .holding(4, 0),
    RcRow::records(
        ExecRow::new(
            "andc_dot_sets_cr0_eq_on_zero",
            PpuInstruction::Andc {
                ra: 5,
                rs: 3,
                rb: 4,
                rc: true,
            },
            &[(3, 0xFF), (4, 0xFF)],
        ),
        EQ,
    ),
    RcRow::records(
        ExecRow::new(
            "orc_dot_sets_cr0_lt_on_negative_result",
            PpuInstruction::Orc {
                ra: 5,
                rs: 3,
                rb: 4,
                rc: true,
            },
            &[(3, 0), (4, 0)],
        ),
        LT,
    ),
    RcRow::records(
        ExecRow::new(
            "xor_dot_sets_cr0_eq_when_operands_equal",
            PpuInstruction::Xor {
                ra: 5,
                rs: 3,
                rb: 4,
                rc: true,
            },
            &[(3, 0xDEAD_BEEF), (4, 0xDEAD_BEEF)],
        ),
        EQ,
    ),
    RcRow::records(
        ExecRow::new(
            "nor_dot_sets_cr0_lt_on_negative_result",
            PpuInstruction::Nor {
                ra: 5,
                rs: 3,
                rb: 4,
                rc: true,
            },
            &[(3, 0), (4, 0)],
        ),
        LT,
    ),
    RcRow::records(
        ExecRow::new(
            "nand_dot_sets_cr0_eq_when_both_all_ones",
            PpuInstruction::Nand {
                ra: 5,
                rs: 3,
                rb: 4,
                rc: true,
            },
            &[(3, u64::MAX), (4, u64::MAX)],
        ),
        EQ,
    ),
    RcRow::records(
        ExecRow::new(
            "eqv_dot_sets_cr0_lt_when_operands_equal",
            PpuInstruction::Eqv {
                ra: 5,
                rs: 3,
                rb: 4,
                rc: true,
            },
            &[(3, 0xDEAD_BEEF), (4, 0xDEAD_BEEF)],
        ),
        LT,
    ),
    RcRow::records(
        ExecRow::new(
            "cntlzw_dot_sets_cr0_gt_on_nonzero_count",
            PpuInstruction::Cntlzw {
                ra: 5,
                rs: 3,
                rc: true,
            },
            &[(3, 0x0000_0000_0010_0000)],
        ),
        GT,
    )
    .holding(5, 11),
    RcRow::records(
        ExecRow::new(
            "extsb_dot_sets_cr0_lt_on_negative_byte",
            PpuInstruction::Extsb {
                ra: 5,
                rs: 3,
                rc: true,
            },
            &[(3, 0x80)],
        ),
        LT,
    ),
    RcRow::records(
        ExecRow::new(
            "extsh_dot_sets_cr0_lt_on_negative_halfword",
            PpuInstruction::Extsh {
                ra: 5,
                rs: 3,
                rc: true,
            },
            &[(3, 0x8000)],
        ),
        LT,
    ),
    RcRow::records(
        ExecRow::new(
            "extsw_dot_sets_cr0_lt_on_negative_word",
            PpuInstruction::Extsw {
                ra: 5,
                rs: 3,
                rc: true,
            },
            &[(3, 0x8000_0000)],
        ),
        LT,
    ),
    // -- Multiply and divide family --
    RcRow::records(
        ExecRow::new(
            "mullw_dot_sets_cr0_lt_on_negative_product",
            PpuInstruction::Mullw {
                rt: 3,
                ra: 1,
                rb: 2,
                oe: false,
                rc: true,
            },
            &[(1, 0xFFFF_FFFF_FFFF_FFFE), (2, 3)],
        ),
        LT,
    ),
    RcRow::records(
        ExecRow::new(
            "mulld_dot_sets_cr0_gt_on_positive_product",
            PpuInstruction::Mulld {
                rt: 5,
                ra: 3,
                rb: 4,
                oe: false,
                rc: true,
            },
            &[(3, 7), (4, 8)],
        ),
        GT,
    ),
    // [PPC-Book1 p:57 s:3.3.8] mulhw leaves RT[0:31], and CR0 LT, GT and EQ in 64-bit mode,
    // undefined: this row records the value CellGov computes.
    RcRow::records(
        ExecRow::new(
            "mulhw_dot_sets_cr0_lt_on_negative_high",
            PpuInstruction::Mulhw {
                rt: 5,
                ra: 3,
                rb: 4,
                rc: true,
            },
            &[(3, (-2i32) as u32 as u64), (4, 3)],
        ),
        LT,
    ),
    RcRow::records(
        ExecRow::new(
            "mulhd_dot_sets_cr0_eq_on_small_product",
            PpuInstruction::Mulhd {
                rt: 5,
                ra: 3,
                rb: 4,
                rc: true,
            },
            &[(3, 7), (4, 8)],
        ),
        EQ,
    ),
    // [PPC-Book1 p:58 s:3.3.8] divw leaves RT[0:31], and CR0 LT, GT and EQ in 64-bit mode,
    // undefined: this row records the value CellGov computes.
    RcRow::records(
        ExecRow::new(
            "divw_dot_compares_the_zero_extended_negative_quotient_as_positive",
            PpuInstruction::Divw {
                rt: 5,
                ra: 3,
                rb: 4,
                oe: false,
                rc: true,
            },
            &[(3, (-12i32) as u32 as u64), (5, u64::MAX), (4, 4)],
        ),
        GT,
    )
    .holding(5, 0x0000_0000_FFFF_FFFD),
    RcRow::records(
        ExecRow::new(
            "divd_dot_sets_cr0_lt_on_negative_quotient",
            PpuInstruction::Divd {
                rt: 5,
                ra: 3,
                rb: 4,
                oe: false,
                rc: true,
            },
            &[(3, (-12i64) as u64), (4, 4)],
        ),
        LT,
    ),
    RcRow::records(
        ExecRow::new(
            "divdu_dot_sets_cr0_eq_on_zero_quotient",
            PpuInstruction::Divdu {
                rt: 5,
                ra: 3,
                rb: 4,
                oe: false,
                rc: true,
            },
            &[(3, 1), (4, 100)],
        ),
        EQ,
    ),
    // -- Shift and rotate family --
    RcRow::records(
        ExecRow::new(
            "slw_dot_reads_gt_when_bit_31_is_set",
            PpuInstruction::Slw {
                ra: 5,
                rs: 3,
                rb: 4,
                rc: true,
            },
            &[(3, 1), (4, 31)],
        ),
        GT,
    )
    .holding(5, 0x8000_0000),
    RcRow::records(
        ExecRow::new(
            "srw_dot_reads_gt_when_bit_31_is_set",
            PpuInstruction::Srw {
                ra: 5,
                rs: 3,
                rb: 4,
                rc: true,
            },
            &[(3, 0x8000_0000), (4, 0)],
        ),
        GT,
    )
    .holding(5, 0x8000_0000),
    // [PPC-Book1 p:77 s:3.3.12.2] slw: shift amounts from 32 to 63 give a zero result.
    RcRow::records(
        ExecRow::new(
            "slw_dot_reads_eq_at_the_32_bit_shift_boundary",
            PpuInstruction::Slw {
                ra: 5,
                rs: 3,
                rb: 4,
                rc: true,
            },
            &[(3, 0xFFFF_FFFF), (4, 32)],
        ),
        EQ,
    )
    .holding(5, 0),
    // [PPC-Book1 p:78 s:3.3.12.2] srw: shift amounts from 32 to 63 give a zero result.
    RcRow::records(
        ExecRow::new(
            "srw_dot_reads_eq_at_the_32_bit_shift_boundary",
            PpuInstruction::Srw {
                ra: 5,
                rs: 3,
                rb: 4,
                rc: true,
            },
            &[(3, 0xFFFF_FFFF), (4, 32)],
        ),
        EQ,
    )
    .holding(5, 0),
    // [PPC-Book1 p:77 s:3.3.12.2] slw reads the shift count from `RB[58:63]`; `RS[0:31]` never reaches RA.
    RcRow::records(
        ExecRow::new(
            "slw_dot_ignores_the_high_half_of_rs_and_still_reads_gt",
            PpuInstruction::Slw {
                ra: 5,
                rs: 3,
                rb: 4,
                rc: true,
            },
            &[(3, 0xFFFF_FFFF_8000_0000), (4, 0)],
        ),
        GT,
    )
    .holding(5, 0x8000_0000),
    RcRow::records(
        ExecRow::new(
            "rlwinm_dot_reads_gt_when_bit_31_is_set",
            PpuInstruction::Rlwinm {
                ra: 5,
                rs: 3,
                sh: 0,
                mb: 0,
                me: 31,
                rc: true,
            },
            &[(3, 0x8000_0000)],
        ),
        GT,
    )
    .holding(5, 0x8000_0000),
    RcRow::records(
        ExecRow::new(
            "rlwnm_dot_reads_gt_when_bit_31_is_set",
            PpuInstruction::Rlwnm {
                ra: 5,
                rs: 3,
                rb: 4,
                mb: 0,
                me: 31,
                rc: true,
            },
            &[(3, 0x8000_0000), (4, 0)],
        ),
        GT,
    )
    .holding(5, 0x8000_0000),
    // With mb <= me the mask stays in the low word, so the high half of RA
    // survives the merge, and its set bit 0 makes CR0 read LT.
    RcRow::records(
        ExecRow::new(
            "rlwimi_dot_reads_lt_from_the_merged_high_half",
            PpuInstruction::Rlwimi {
                ra: 5,
                rs: 3,
                sh: 0,
                mb: 0,
                me: 31,
                rc: true,
            },
            &[(3, 1), (5, 0x8000_0000_0000_0000)],
        ),
        LT,
    )
    .holding(5, 0x8000_0000_0000_0001),
    RcRow::records(
        ExecRow::new(
            "sradi_dot_sets_cr0",
            PpuInstruction::Sradi {
                ra: 5,
                rs: 3,
                sh: 8,
                rc: true,
            },
            &[(3, 0x8000_0000_0000_0000)],
        ),
        LT,
    ),
    // rldimi. rA,rS,32,0 merges RS rotated left by 32 into the high half
    // and keeps the low half of the prior RA.
    RcRow::records(
        ExecRow::new(
            "rldimi_dot_sets_cr0_from_merged_value",
            PpuInstruction::Rldimi {
                ra: 5,
                rs: 3,
                sh: 32,
                mb: 0,
                rc: true,
            },
            &[(3, 0x1), (5, 0xFFFF_FFFF_FFFF_FFFF)],
        ),
        GT,
    )
    .holding(5, 0x0000_0001_FFFF_FFFF),
    RcRow::records(
        ExecRow::new(
            "sld_dot_sets_cr0_lt_on_high_bit_result",
            PpuInstruction::Sld {
                ra: 5,
                rs: 3,
                rb: 4,
                rc: true,
            },
            &[(3, 1), (4, 63)],
        ),
        LT,
    ),
    RcRow::records(
        ExecRow::new(
            "sld_dot_sets_cr0_eq_when_shift_ge_64",
            PpuInstruction::Sld {
                ra: 5,
                rs: 3,
                rb: 4,
                rc: true,
            },
            &[(3, 0xFFFF_FFFF_FFFF_FFFF), (4, 64)],
        ),
        EQ,
    ),
    RcRow::records(
        ExecRow::new(
            "srd_dot_sets_cr0_gt_when_high_bit_shifted_into_payload",
            PpuInstruction::Srd {
                ra: 5,
                rs: 3,
                rb: 4,
                rc: true,
            },
            &[(3, 0x8000_0000_0000_0000), (4, 1)],
        ),
        GT,
    ),
    RcRow::records(
        ExecRow::new(
            "rldicr_dot_sets_cr0_eq_on_zero",
            PpuInstruction::Rldicr {
                ra: 5,
                rs: 3,
                sh: 0,
                me: 63,
                rc: true,
            },
            &[(3, 0)],
        ),
        EQ,
    ),
    // sh=63, mb=0 rotates bit 63 into the MSB and keeps only the MSB.
    RcRow::records(
        ExecRow::new(
            "rldic_dot_sets_cr0_lt_on_high_bit_set",
            PpuInstruction::Rldic {
                ra: 5,
                rs: 3,
                sh: 63,
                mb: 0,
                rc: true,
            },
            &[(3, 1)],
        ),
        LT,
    ),
    RcRow::records(
        ExecRow::new(
            "rldcl_dot_sets_cr0_eq_on_zero",
            PpuInstruction::Rldcl {
                ra: 5,
                rs: 3,
                rb: 4,
                mb: 0,
                rc: true,
            },
            &[(3, 0), (4, 0)],
        ),
        EQ,
    ),
    RcRow::records(
        ExecRow::new(
            "rldcr_dot_sets_cr0_gt_on_positive",
            PpuInstruction::Rldcr {
                ra: 5,
                rs: 3,
                rb: 4,
                me: 63,
                rc: true,
            },
            &[(3, 0x1), (4, 8)],
        ),
        GT,
    ),
];

/// Runs the row from a CR0 that holds the complement of the expected nibble,
/// so that the instruction must write each of the four CR0 bits.
fn assert_records_cr0(r: &RcRow<'_>) {
    let label = r.row.label();
    let mut s = r.row.seeded_state();
    s.set_cr_field(0, !r.cr0 & 0xF);
    r.row.run_no_mem(&mut s);
    let cr0 = s.cr_field(0);
    assert_eq!(
        cr0, r.cr0,
        "{label}: CR0 {cr0:#06b}, expected {:#06b}",
        r.cr0
    );
    if let Some((reg, value)) = r.result {
        assert_eq!(
            s.gpr[reg], value,
            "{label}: r{reg} {:#x}, expected {value:#x}",
            s.gpr[reg]
        );
    }
}

#[test]
fn every_rc_form_records_cr0_from_its_result() {
    assert_eq!(RC_ROWS.len(), 50);
    for r in RC_ROWS {
        assert_records_cr0(r);
    }
}
