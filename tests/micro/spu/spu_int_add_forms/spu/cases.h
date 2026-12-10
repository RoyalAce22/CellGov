/* Cases for spu_int_add_forms.
 *
 * Instruction words are built here, not assembled, so that every
 * immediate field value can be reached; the register fields are the
 * ones spu/runner.S pins. The formats are
 *
 *   RR   [SPU-ISA p:28]  OP[0:10]  RB[11:17] RA[18:24] RT[25:31]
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
#define W_RI10(op, i) (((op) << 24) | (((i) & 0x3FFu) << 14) | (CGOV_RA << 7) | CGOV_RT)

#define W_AH   W_RR(0x0C8u)        /* ah   rt,ra,rb  [SPU-ISA p:58] */
#define W_A    W_RR(0x0C0u)        /* a    rt,ra,rb  [SPU-ISA p:60] */
#define W_SFH  W_RR(0x048u)        /* sfh  rt,ra,rb  [SPU-ISA p:62] */
#define W_SF   W_RR(0x040u)        /* sf   rt,ra,rb  [SPU-ISA p:64] */

#define W_AHI(i)  W_RI10(0x1Du, (i))   /* ahi  rt,ra,i10 [SPU-ISA p:59] */
#define W_AI(i)   W_RI10(0x1Cu, (i))   /* ai   rt,ra,i10 [SPU-ISA p:61] */
#define W_SFHI(i) W_RI10(0x0Du, (i))   /* sfhi rt,ra,i10 [SPU-ISA p:63] */
#define W_SFI(i)  W_RI10(0x0Cu, (i))   /* sfi  rt,ra,i10 [SPU-ISA p:65] */

/* The shared operand set: 12 quadwords that hold, in some slot and for
 * the byte, halfword and word element widths, zero, one, a small
 * positive value, all ones, a small negative value, the most positive
 * and most negative signed element, the most negative plus one, an
 * element whose low half is all ones (so that adding one carries across
 * the half boundary) and an element whose high half is set and low half
 * is zero. OPSET[3], [4], [6], [9], [10] and [11] have four slots that
 * differ from each other; OPSET[10] and OPSET[11] have sixteen distinct
 * bytes. */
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

/* Operands for the wrap and element-boundary classes: every slot of a
 * quadword holds the same edge value for both the halfword and the word
 * forms. */
static const cgq WRAP[8] = {
    {{ 0xFFFFFFFFu, 0xFFFFFFFFu, 0xFFFFFFFFu, 0xFFFFFFFFu }},  /* -1 */
    {{ 0x00000001u, 0x00000001u, 0x00000001u, 0x00000001u }},  /* +1 */
    {{ 0x7FFFFFFFu, 0x7FFF7FFFu, 0x7FFFFFFFu, 0x7FFF7FFFu }},  /* max */
    {{ 0x80000000u, 0x80008000u, 0x80000000u, 0x80008000u }},  /* min */
    {{ 0x0000FFFFu, 0x0000FFFFu, 0x0000FFFFu, 0x0000FFFFu }},  /* low half ones */
    {{ 0xFFFF0000u, 0xFFFF0000u, 0xFFFF0000u, 0xFFFF0000u }},  /* high half set */
    {{ 0x00010000u, 0x00010000u, 0x00010000u, 0x00010000u }},  /* one, high half */
    {{ 0xFFFFFFFEu, 0xFFFFFFFEu, 0xFFFFFFFEu, 0xFFFFFFFEu }},  /* -2 */
};

/* Ordered (RA, RB) index pairs into WRAP: sums and differences that
 * wrap past the element width, and a carry or borrow that would cross
 * into the next element if the form did not cut it at the element
 * boundary (pairs 4,1 and 1,4 for the halfword forms). */
#define NWRAP 16
static const unsigned char WRAP_PAIRS[NWRAP][2] = {
    { 0, 1 }, { 1, 0 }, { 2, 1 }, { 1, 2 }, { 3, 0 }, { 0, 3 },
    { 4, 1 }, { 1, 4 }, { 5, 6 }, { 6, 5 }, { 0, 0 }, { 7, 1 },
    { 1, 7 }, { 3, 3 }, { 2, 2 }, { 4, 4 },
};

/* 4 x 144 register pairs + 4 x 16 wrap pairs + 4 x 8 x 12 immediates. */
#define CGOV_CASES (4 * NOPS * NOPS + 4 * NWRAP + 4 * NI10 * NOPS)

static void cgov_cases(void)
{
    static const unsigned int RR_FORMS[4] = { W_AH, W_A, W_SFH, W_SF };
    unsigned int f, i, j, k;

    /* Class 1: every ordered pair of the shared operand set, for ah, a,
     * sfh and sf. Class 2 and class 3 are in these pairs too: OPSET[2]
     * with OPSET[1] wraps, OPSET[4] holds the signed extremes, and
     * OPSET[5] carries across the half boundary. */
    for (f = 0; f < 4; f++)
        for (i = 0; i < NOPS; i++)
            for (j = 0; j < NOPS; j++)
                CASE(RR_FORMS[f], &OPSET[i], &OPSET[j], &ZERO, &ZERO);

    /* Classes 2 and 3 again, on operands whose every slot is the edge
     * value for the width the form uses. */
    for (f = 0; f < 4; f++)
        for (k = 0; k < NWRAP; k++)
            CASE(RR_FORMS[f], &WRAP[WRAP_PAIRS[k][0]],
                 &WRAP[WRAP_PAIRS[k][1]], &ZERO, &ZERO);

    /* Class 4: the shared I10 classes on twelve quadwords. ahi and sfhi
     * sign-extend the field to 16 bits, ai and sfi to 32 bits. */
    for (k = 0; k < NI10; k++)
        for (i = 0; i < NOPS; i++) {
            unsigned int v = I10[k];
            CASE(W_AHI(v), &OPSET[i], &ZERO, &ZERO, &ZERO);
            CASE(W_AI(v), &OPSET[i], &ZERO, &ZERO, &ZERO);
            CASE(W_SFHI(v), &OPSET[i], &ZERO, &ZERO, &ZERO);
            CASE(W_SFI(v), &OPSET[i], &ZERO, &ZERO, &ZERO);
        }
}
