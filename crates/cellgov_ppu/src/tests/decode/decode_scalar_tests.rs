//! Individual scalar / vector encodings, one table row per instruction.

use super::table::{assert_rows_decode, DecodeRow};
use super::*;

fn decode_cases() -> Vec<DecodeRow> {
    vec![
        (
            "lvsr v12, r0, r9",
            0x7d80_484c,
            PpuInstruction::Lvsr {
                vt: 12,
                ra: 0,
                rb: 9,
            },
        ),
        // li r3, 42 -> addi r3, r0, 42
        (
            "li r3, 42",
            0x3860_002A,
            PpuInstruction::Addi {
                rt: 3,
                ra: 0,
                imm: 42,
            },
        ),
        (
            "oris r2, r2, 3",
            0x6442_0003,
            PpuInstruction::Oris {
                ra: 2,
                rs: 2,
                imm: 3,
            },
        ),
        (
            "stwu r1, -128(r1)",
            0x9421_FF80,
            PpuInstruction::Stwu {
                rs: 1,
                ra: 1,
                imm: -128,
            },
        ),
        (
            "stdu r1, -112(r1)",
            0xF821_FF91,
            PpuInstruction::Stdu {
                rs: 1,
                ra: 1,
                imm: -112,
            },
        ),
        // clrldi r9, r3, 61 -> rldicl r9, r3, 0, 61
        (
            "clrldi r9, r3, 61",
            0x7869_0760,
            PpuInstruction::Rldicl {
                ra: 9,
                rs: 3,
                sh: 0,
                mb: 61,
                rc: false,
            },
        ),
        // sldi r9, r3, 4 -> rldicr r9, r3, 4, 59
        (
            "sldi r9, r3, 4",
            0x7869_26E4,
            PpuInstruction::Rldicr {
                ra: 9,
                rs: 3,
                sh: 4,
                me: 59,
                rc: false,
            },
        ),
        (
            "sth r6, -24(r1)",
            0xb0c1_ffe8,
            PpuInstruction::Sth {
                rs: 6,
                ra: 1,
                imm: -24,
            },
        ),
        (
            "vxor v0, v0, v0",
            0x1000_04C4,
            PpuInstruction::Vxor {
                vt: 0,
                va: 0,
                vb: 0,
            },
        ),
        // DS=-2 sign-extended through the shift-left-2.
        (
            "ldu r7, -8(r4)",
            0xE8E4_FFF9,
            PpuInstruction::Ldu {
                rt: 7,
                ra: 4,
                imm: -8,
            },
        ),
        (
            "ld r3, 0(r4)",
            0xE864_0000,
            PpuInstruction::Ld {
                rt: 3,
                ra: 4,
                imm: 0,
            },
        ),
        (
            "lwa r3, 8(r4)",
            (58u32 << 26) | (3u32 << 21) | (4u32 << 16) | 0x000A,
            PpuInstruction::Lwa {
                rt: 3,
                ra: 4,
                imm: 8,
            },
        ),
        (
            "addic. r3, r4, -1",
            (13u32 << 26) | (3u32 << 21) | (4u32 << 16) | 0xFFFF,
            PpuInstruction::AddicDot {
                rt: 3,
                ra: 4,
                imm: -1,
            },
        ),
        (
            "andis. r3, r4, 0x00FF",
            (29u32 << 26) | (4u32 << 21) | (3u32 << 16) | 0x00FF,
            PpuInstruction::AndisDot {
                ra: 3,
                rs: 4,
                imm: 0x00FF,
            },
        ),
        (
            "rlwnm r0, r0, r8, 0, 31",
            0x5C00_403E,
            PpuInstruction::Rlwnm {
                ra: 0,
                rs: 0,
                rb: 8,
                mb: 0,
                me: 31,
                rc: false,
            },
        ),
        (
            "adde r3, r0, r29",
            0x7C60_E914,
            PpuInstruction::Adde {
                rt: 3,
                ra: 0,
                rb: 29,
                oe: false,
                rc: false,
            },
        ),
        (
            "mulhdu r0, r0, r11",
            0x7C00_5812,
            PpuInstruction::Mulhdu {
                rt: 0,
                ra: 0,
                rb: 11,
                rc: false,
            },
        ),
        (
            "lbzu r0, 1(r9)",
            0x8C09_0001,
            PpuInstruction::Lbzu {
                rt: 0,
                ra: 9,
                imm: 1,
            },
        ),
        // mr r31, r3 -> or r31, r3, r3
        (
            "mr r31, r3",
            0x7C7F_1B78,
            PpuInstruction::Or {
                ra: 31,
                rs: 3,
                rb: 3,
                rc: false,
            },
        ),
        (
            "orc r0, r11, r28",
            0x7D60_E338,
            PpuInstruction::Orc {
                ra: 0,
                rs: 11,
                rb: 28,
                rc: false,
            },
        ),
        (
            "addze r0, r0",
            0x7C00_0194,
            PpuInstruction::Addze {
                rt: 0,
                ra: 0,
                oe: false,
                rc: false,
            },
        ),
        (
            "cntlzd r0, r11",
            0x7D60_0074,
            PpuInstruction::Cntlzd {
                ra: 0,
                rs: 11,
                rc: false,
            },
        ),
        (
            "stfsu f13, 8(r8)",
            0xD5A8_0008,
            PpuInstruction::Stfsu {
                frs: 13,
                ra: 8,
                imm: 8,
            },
        ),
        (
            "stfdu f1, -8(r1)",
            0xDC21_FFF8,
            PpuInstruction::Stfdu {
                frs: 1,
                ra: 1,
                imm: -8,
            },
        ),
        (
            "mulhw r0, r0, r9",
            0x7C00_4896,
            PpuInstruction::Mulhw {
                rt: 0,
                ra: 0,
                rb: 9,
                rc: false,
            },
        ),
        (
            "stfiwx f13, r0, r9",
            0x7DA0_4FAE,
            PpuInstruction::Stfiwx {
                frs: 13,
                ra: 0,
                rb: 9,
            },
        ),
        (
            "lfsx fr13, r3, r0",
            0x7DA3_042E,
            PpuInstruction::Lfsx {
                frt: 13,
                ra: 3,
                rb: 0,
            },
        ),
        // Primary 11, BF=0, L=1 selects cmpdi.
        (
            "cmpdi cr0, r3, 0",
            0x2C23_0000,
            PpuInstruction::Cmpdi {
                bf: 0,
                ra: 3,
                imm: 0,
            },
        ),
        (
            "cmpwi cr0, r3, 0",
            0x2C03_0000,
            PpuInstruction::Cmpwi {
                bf: 0,
                ra: 3,
                imm: 0,
            },
        ),
        // Primary 10, L=1 selects cmpldi.
        (
            "cmpldi cr0, r3, 0",
            0x2823_0000,
            PpuInstruction::Cmpldi {
                bf: 0,
                ra: 3,
                imm: 0,
            },
        ),
        (
            "stbu r6, -4(r1)",
            0x9CC1_FFFC,
            PpuInstruction::Stbu {
                rs: 6,
                ra: 1,
                imm: -4,
            },
        ),
        (
            "sthu r5, -8(r1)",
            0xB4A1_FFF8,
            PpuInstruction::Sthu {
                rs: 5,
                ra: 1,
                imm: -8,
            },
        ),
        // Primary=30, RS=4, RA=5, sh_lo=4 (SH&0x1F), mb_lo=32&0x1F=0,
        // mb_hi=(32>>5)&1 = 1, xo=2, sh_hi=0, Rc=0.
        (
            "rldic r5, r4, 4, 32",
            (30 << 26) | (4u32 << 21) | (5u32 << 16) | (4u32 << 11) | (1u32 << 5) | (2u32 << 2),
            PpuInstruction::Rldic {
                ra: 5,
                rs: 4,
                sh: 4,
                mb: 32,
                rc: false,
            },
        ),
        (
            "rldimi r5, r4, 16, 0",
            (30 << 26) | (4u32 << 21) | (5u32 << 16) | (16u32 << 11) | (3u32 << 2),
            PpuInstruction::Rldimi {
                ra: 5,
                rs: 4,
                sh: 16,
                mb: 0,
                rc: false,
            },
        ),
        (
            "srad r6, r5, r7",
            (31u32 << 26) | (5u32 << 21) | (6u32 << 16) | (7u32 << 11) | (794u32 << 1),
            PpuInstruction::Srad {
                ra: 6,
                rs: 5,
                rb: 7,
                rc: false,
            },
        ),
        (
            "add. r3, r4, r5",
            (31u32 << 26) | (3u32 << 21) | (4u32 << 16) | (5u32 << 11) | (266u32 << 1) | 1,
            PpuInstruction::Add {
                rt: 3,
                ra: 4,
                rb: 5,
                oe: false,
                rc: true,
            },
        ),
        (
            "addo r3, r4, r5",
            (31u32 << 26)
                | (3u32 << 21)
                | (4u32 << 16)
                | (5u32 << 11)
                | (1u32 << 10)
                | (266u32 << 1),
            PpuInstruction::Add {
                rt: 3,
                ra: 4,
                rb: 5,
                oe: true,
                rc: false,
            },
        ),
        (
            "or. r3, r4, r5",
            (31u32 << 26) | (4u32 << 21) | (3u32 << 16) | (5u32 << 11) | (444u32 << 1) | 1,
            PpuInstruction::Or {
                ra: 3,
                rs: 4,
                rb: 5,
                rc: true,
            },
        ),
        (
            "rldicl. r5, r4, 0, 29",
            (30u32 << 26) | (4u32 << 21) | (5u32 << 16) | (29u32 << 6) | 1,
            PpuInstruction::Rldicl {
                ra: 5,
                rs: 4,
                sh: 0,
                mb: 29,
                rc: true,
            },
        ),
        (
            "dcbz r6, r7",
            (31u32 << 26) | (6u32 << 16) | (7u32 << 11) | (1014u32 << 1),
            PpuInstruction::Dcbz { ra: 6, rb: 7 },
        ),
        // Primary=4, VT=3, VA=1, VB=2, SHB=4 in the low nibble of the
        // vc slot (bits 21..25), xo_6=0x2C in bits 0..5.
        (
            "vsldoi v3, v1, v2, 4",
            (4u32 << 26) | (3u32 << 21) | (1u32 << 16) | (2u32 << 11) | (4u32 << 6) | 0x2C,
            PpuInstruction::Vsldoi {
                vt: 3,
                va: 1,
                vb: 2,
                shb: 4,
            },
        ),
    ]
}

#[test]
fn decode_scalar_encodings_decode_to_named_variants() {
    assert_rows_decode(&decode_cases());
}
