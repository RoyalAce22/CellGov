/* Cases for spu_int_multiply_forms.
 *
 * Instruction words are built here, not assembled, so that every
 * immediate field value can be reached; the register fields are the
 * ones spu/runner.S pins. The formats are
 *
 *   RR   [SPU-ISA p:28]  OP[0:10]  RB[11:17] RA[18:24] RT[25:31]
 *   RRR  [SPU-ISA p:28]  OP[0:3]   RT[4:10]  RB[11:17] RA[18:24] RC[25:31]
 *   RI10 [SPU-ISA p:29]  OP[0:7]   I10[8:17] RA[18:24] RT[25:31]
 *
 * and every opcode below is the one spu-as emits for the mnemonic with
 * these register operands.
 */

#define CGOV_RA 70u
#define CGOV_RB 71u
#define CGOV_RC 72u
#define CGOV_RT 73u

#define W_RR(op)      (((op) << 21) | (CGOV_RB << 14) | (CGOV_RA << 7) | CGOV_RT)
#define W_RRR(op)     (((op) << 28) | (CGOV_RT << 21) | (CGOV_RB << 14) \
                       | (CGOV_RA << 7) | CGOV_RC)
#define W_RI10(op, i) (((op) << 24) | (((i) & 0x3FFu) << 14) | (CGOV_RA << 7) | CGOV_RT)

#define W_MPY     W_RR(0x3C4u)     /* mpy     rt,ra,rb [SPU-ISA p:72] */
#define W_MPYU    W_RR(0x3CCu)     /* mpyu    rt,ra,rb [SPU-ISA p:73] */
#define W_MPYH    W_RR(0x3C5u)     /* mpyh    rt,ra,rb [SPU-ISA p:77] */
#define W_MPYS    W_RR(0x3C7u)     /* mpys    rt,ra,rb [SPU-ISA p:78] */
#define W_MPYHH   W_RR(0x3C6u)     /* mpyhh   rt,ra,rb [SPU-ISA p:79] */
#define W_MPYHHU  W_RR(0x3CEu)     /* mpyhhu  rt,ra,rb [SPU-ISA p:81] */
#define W_MPYHHA  W_RR(0x346u)     /* mpyhha  rt,ra,rb [SPU-ISA p:80] */
#define W_MPYHHAU W_RR(0x34Eu)     /* mpyhhau rt,ra,rb [SPU-ISA p:82] */
#define W_MPYA    W_RRR(0xCu)      /* mpya    rt,ra,rb,rc [SPU-ISA p:76] */

#define W_MPYI(i)  W_RI10(0x74u, (i))  /* mpyi  rt,ra,i10 [SPU-ISA p:74] */
#define W_MPYUI(i) W_RI10(0x75u, (i))  /* mpyui rt,ra,i10 [SPU-ISA p:75] */

/* The shared operand set: 12 quadwords that hold, in some slot and for
 * the byte, halfword and word element widths, zero, one, a small
 * positive value, all ones, a small negative value, the most positive
 * and most negative signed element, the most negative plus one, an
 * element whose low half is all ones and an element whose high half is
 * set and low half is zero. OPSET[3], [4], [6], [9], [10] and [11] have
 * four slots that differ from each other; OPSET[10] and OPSET[11] have
 * sixteen distinct bytes. */
#define NOPS 12
static const cgq OPSET[NOPS] = {
    {{ 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u }},
    {{ 0x00000001u, 0x00000001u, 0x00000001u, 0x00000001u }},
    {{ 0xFFFFFFFFu, 0xFFFFFFFFu, 0xFFFFFFFFu, 0xFFFFFFFFu }},
    {{ 0x00000000u, 0x00000001u, 0x00000005u, 0xFFFFFFFBu }},
    {{ 0x7FFFFFFFu, 0x80000000u, 0x80000001u, 0x7FFFFFFEu }},
    {{ 0x0000FFFFu, 0xFFFF0000u, 0x0000FFFFu, 0xFFFF0000u }},
    {{ 0x00010005u, 0x7FFF8000u, 0x8001FFFFu, 0xFFFB0007u }},
    {{ 0x00FFFF00u, 0xFF0000FFu, 0x00FFFF00u, 0xFF0000FFu }},
    {{ 0x7F7F7F7Fu, 0x80808080u, 0x81818181u, 0xFBFBFBFBu }},
    {{ 0x000105FFu, 0x0F0FF0F0u, 0x3C5AA5C3u, 0x7F80FF01u }},
    {{ 0x0F1E2D3Cu, 0x4B5A6978u, 0x8796A5B4u, 0xC3D2E1F0u }},
    {{ 0x00112233u, 0x44556677u, 0x8899AABBu, 0xCCDDEEFFu }},
};

static const cgq ZERO = {{ 0u, 0u, 0u, 0u }};

/* The shared I10 immediate classes [SPU-ISA p:59]: zero, one, minus
 * one, the most positive and most negative field values, a value with
 * bit 7 of the low byte set and the two high field bits clear, a value
 * whose low 8 bits are zero and whose high field bits are not, and one
 * mixed value. */
#define NI10 8
static const unsigned short I10[NI10] = {
    0x000u, 0x001u, 0x3FFu, 0x1FFu, 0x200u, 0x080u, 0x100u, 0x155u
};

/* Halves chosen for the forms' halfword operands: MH[0] and MH[1] have
 * a zero high half and every edge value in the low half, MH[2] and
 * MH[3] the reverse, and MH[4] to MH[11] hold both halves set to values
 * that differ from each other. A form that reads the wrong half, the
 * wrong signedness or ignores the wrong half answers differently on
 * these than on the shared set.
 *
 * MH[0] with MH[0] has the most negative 16-bit value times itself in
 * word 3 and the most positive times itself in word 2; MH[4] with
 * MH[4] has the most negative times itself in both halves. */
#define NMH 12
static const cgq MH[NMH] = {
    {{ 0x00000000u, 0x00000001u, 0x00007FFFu, 0x00008000u }},
    {{ 0x0000FFFFu, 0x00008001u, 0x00000005u, 0x0000FFFBu }},
    {{ 0x00000000u, 0x00010000u, 0x7FFF0000u, 0x80000000u }},
    {{ 0xFFFF0000u, 0x80010000u, 0x00050000u, 0xFFFB0000u }},
    {{ 0x7FFF8000u, 0x80007FFFu, 0x7FFF7FFFu, 0x80008000u }},
    {{ 0xFFFF0001u, 0x0001FFFFu, 0xFFFFFFFFu, 0x00010001u }},
    {{ 0x12345678u, 0x9ABCDEF0u, 0x0F0FF0F0u, 0xF0F00F0Fu }},
    {{ 0x80007FFFu, 0x7FFF8000u, 0xFFFF8000u, 0x8000FFFFu }},
    {{ 0x00030007u, 0xFFFD0007u, 0x0007FFFDu, 0xFFFDFFFDu }},
    {{ 0x1234ABCDu, 0xABCD1234u, 0x7FFFABCDu, 0xABCD7FFFu }},
    {{ 0x00008000u, 0x80000000u, 0xFFFF7FFFu, 0x7FFFFFFFu }},
    {{ 0x55553333u, 0xCCCCAAAAu, 0x3333CCCCu, 0xAAAA5555u }},
};

/* The first six of MH run as every ordered pair; these are the extra
 * ordered pairs over the rest. */
#define NMHP 12
static const unsigned char MH_PAIRS[NMHP][2] = {
    { 6, 4 }, { 4, 6 }, { 7, 0 }, { 0, 7 }, { 8, 9 }, { 9, 8 },
    { 10, 11 }, { 11, 10 }, { 6, 6 }, { 7, 7 }, { 10, 4 }, { 5, 10 },
};

/* Addends for the accumulate forms: zero, small positive values, a
 * negative value, and values that make the sum wrap past 2^32. */
#define NADD 4
static const cgq ADD[NADD] = {
    {{ 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u }},
    {{ 0x00000001u, 0x00000005u, 0x00000064u, 0x000003E8u }},
    {{ 0xFFFFFFFFu, 0xFFFFFFFBu, 0xFFFF8000u, 0x80000000u }},
    {{ 0xFFFFFFFFu, 0x7FFFFFFFu, 0xFFFF0000u, 0xFFFFFFFEu }},
};

#define NMH6 6

/* 6 x 144 + 6 x (36 + 12) + 3 x 144 x 4 + 2 x 8 x 12.
 *
 * Class 13 alone is 1728 of these cases, and with the 96-byte record of
 * spu/record.h the whole table has to stay under 3124 cases to keep the
 * result frame inside 300000 bytes. The shared operand set is already at
 * its minimum of 12 quadwords, so the narrowing falls on class 14, which
 * runs its eight immediate classes over those 12 quadwords and not over
 * the halfword operands as well: OPSET[5], [6] and [7] already hold
 * halves with the 16-bit sign bit set in one half and clear in the
 * other, which is what the halfword operands added there. Every class
 * keeps every form. */
#define CGOV_CASES (6 * NOPS * NOPS + 6 * (NMH6 * NMH6 + NMHP) \
                    + 3 * NOPS * NOPS * NADD + 2 * NI10 * NOPS)

static void cgov_cases(void)
{
    static const unsigned int SIMPLE[6] = {
        W_MPY, W_MPYU, W_MPYH, W_MPYS, W_MPYHH, W_MPYHHU
    };
    unsigned int f, i, j, k;

    /* Class 9: every ordered pair of the shared operand set. */
    for (f = 0; f < 6; f++)
        for (i = 0; i < NOPS; i++)
            for (j = 0; j < NOPS; j++)
                CASE(SIMPLE[f], &OPSET[i], &OPSET[j], &ZERO, &ZERO);

    /* Classes 10, 11 and 12: the halfword operands, every ordered pair
     * of the first six and twelve further pairs. */
    for (f = 0; f < 6; f++) {
        for (i = 0; i < NMH6; i++)
            for (j = 0; j < NMH6; j++)
                CASE(SIMPLE[f], &MH[i], &MH[j], &ZERO, &ZERO);
        for (k = 0; k < NMHP; k++)
            CASE(SIMPLE[f], &MH[MH_PAIRS[k][0]], &MH[MH_PAIRS[k][1]],
                 &ZERO, &ZERO);
    }

    /* Class 13: the accumulate forms with four addends. mpya takes its
     * addend in RC; mpyhha and mpyhhau add into RT, so the addend is
     * the RT input the case records. */
    for (k = 0; k < NADD; k++)
        for (i = 0; i < NOPS; i++)
            for (j = 0; j < NOPS; j++) {
                CASE(W_MPYA, &OPSET[i], &OPSET[j], &ADD[k], &ZERO);
                CASE(W_MPYHHA, &OPSET[i], &OPSET[j], &ZERO, &ADD[k]);
                CASE(W_MPYHHAU, &OPSET[i], &OPSET[j], &ZERO, &ADD[k]);
            }

    /* Class 14: the shared I10 classes, each on the twelve quadwords of
     * the shared operand set. */
    for (k = 0; k < NI10; k++) {
        unsigned int v = I10[k];
        for (i = 0; i < NOPS; i++) {
            CASE(W_MPYI(v), &OPSET[i], &ZERO, &ZERO, &ZERO);
            CASE(W_MPYUI(v), &OPSET[i], &ZERO, &ZERO, &ZERO);
        }
    }
}
