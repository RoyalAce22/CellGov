/* Cases for spu_int_carry_forms.
 *
 * Instruction words are built here, not assembled, so that every
 * register and immediate field value can be reached; the register
 * fields are the ones spu/runner.S pins. The format is
 *
 *   RR [SPU-ISA p:28]  OP[0:10] RB[11:17] RA[18:24] RT[25:31]
 *
 * and every opcode below is the one spu-as emits for the mnemonic with
 * these register operands.
 */

#define CGOV_RA 70u
#define CGOV_RB 71u
#define CGOV_RC 72u
#define CGOV_RT 73u

#define W_RR(op) (((op) << 21) | (CGOV_RB << 14) | (CGOV_RA << 7) | CGOV_RT)

#define W_CG   W_RR(0x0C2u)        /* cg   rt,ra,rb [SPU-ISA p:67] */
#define W_BG   W_RR(0x042u)        /* bg   rt,ra,rb [SPU-ISA p:70] */
#define W_ADDX W_RR(0x340u)        /* addx rt,ra,rb [SPU-ISA p:66] */
#define W_SFX  W_RR(0x341u)        /* sfx  rt,ra,rb [SPU-ISA p:68] */
#define W_CGX  W_RR(0x342u)        /* cgx  rt,ra,rb [SPU-ISA p:69] */
#define W_BGX  W_RR(0x343u)        /* bgx  rt,ra,rb [SPU-ISA p:71] */

/* The shared operand set: 12 quadwords that hold, in some slot and for
 * the byte, halfword and word element widths, zero, one, a small
 * positive value, all ones, a small negative value, the most positive
 * and most negative signed element, the most negative plus one, an
 * element whose low half is all ones (so that adding one carries across
 * the half boundary) and an element whose high half is set and low half
 * is zero. OPSET[3], [4], [6], [9], [10] and [11] have four slots that
 * differ from each other; OPSET[10] and OPSET[11] have sixteen distinct
 * bytes.
 *
 * The ordered pairs of this set cover the unsigned relations class 5
 * asks for: OPSET[2] with OPSET[1] sums to exactly 2^32 and OPSET[2]
 * with OPSET[0] to exactly 2^32 - 1, the twelve pairs (i, i) have RA
 * equal to RB, and OPSET[1] with OPSET[0] has RA one more than RB
 * (OPSET[0] with OPSET[1] one less). */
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

/* Class 5 again, on quadwords whose every word is an unsigned edge of
 * cg and bg: sums of exactly 2^32 and 2^32 - 1, equal words, and words
 * one apart in each direction. */
static const cgq CB[8] = {
    {{ 0xFFFFFFFFu, 0xFFFFFFFFu, 0xFFFFFFFFu, 0xFFFFFFFFu }},
    {{ 0x00000001u, 0x00000001u, 0x00000001u, 0x00000001u }},
    {{ 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u }},
    {{ 0x7FFFFFFFu, 0x80000000u, 0xFFFFFFFEu, 0x00000002u }},
    {{ 0x80000000u, 0x7FFFFFFFu, 0x00000001u, 0xFFFFFFFEu }},
    {{ 0x12345678u, 0x12345678u, 0x12345679u, 0x12345677u }},
    {{ 0x12345678u, 0x12345679u, 0x12345678u, 0x12345678u }},
    {{ 0xFFFFFFFEu, 0xFFFFFFFFu, 0x00000002u, 0x00000001u }},
};

#define NCB 16
static const unsigned char CB_PAIRS[NCB][2] = {
    { 0, 1 }, { 1, 0 }, { 0, 2 }, { 2, 0 }, { 3, 4 }, { 4, 3 },
    { 5, 6 }, { 6, 5 }, { 0, 0 }, { 1, 1 }, { 7, 1 }, { 1, 7 },
    { 3, 3 }, { 4, 4 }, { 5, 5 }, { 6, 6 },
};

/* Class 6: the carry or borrow input is bit 31 of each slot of RT. */
#define NRTI 3
static const cgq RT_IN[NRTI] = {
    {{ 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u }},  /* input 0 */
    {{ 0x00000001u, 0x00000001u, 0x00000001u, 0x00000001u }},  /* input 1 */
    {{ 0x00000001u, 0x00000000u, 0x00000000u, 0x00000001u }},  /* differing */
};

/* Class 7: RT inputs whose reserved bits 0 to 30 are not zero. The
 * document says they should be zero; what the console answers is what
 * these cases pin. */
#define NRTR 4
static const cgq RT_RSVD[NRTR] = {
    {{ 0xFFFFFFFEu, 0xFFFFFFFEu, 0xFFFFFFFEu, 0xFFFFFFFEu }},  /* input 0 */
    {{ 0xFFFFFFFFu, 0xFFFFFFFFu, 0xFFFFFFFFu, 0xFFFFFFFFu }},  /* input 1 */
    {{ 0xAAAAAAAAu, 0xAAAAAAAAu, 0xAAAAAAAAu, 0xAAAAAAAAu }},  /* input 0 */
    {{ 0x55555555u, 0x55555555u, 0x55555555u, 0x55555555u }},  /* input 1 */
};

/* Class 8: operands where the carry or borrow input decides the
 * carry-out. (X[0], X[1]) and (X[2], X[3]) sum to exactly 2^32 - 1 in
 * every word but the last of the first pair, which is exactly 2^32;
 * (X[4], X[4]) has RA equal to RB. */
static const cgq X[5] = {
    {{ 0xFFFFFFFEu, 0x7FFFFFFFu, 0x12345678u, 0x80000000u }},
    {{ 0x00000001u, 0x80000000u, 0xEDCBA987u, 0x80000000u }},
    {{ 0x00000000u, 0xFFFFFFFFu, 0x00000001u, 0x7FFFFFFFu }},
    {{ 0xFFFFFFFFu, 0x00000000u, 0xFFFFFFFEu, 0x80000000u }},
    {{ 0x80000000u, 0x00000000u, 0xFFFFFFFFu, 0x7FFFFFFFu }},
};

#define NX 6
static const unsigned char X_PAIRS[NX][2] = {
    { 0, 1 }, { 1, 0 }, { 2, 3 }, { 3, 2 }, { 4, 4 }, { 0, 0 },
};

/* Pairs of the shared set used for the reserved-bit class: the twelve
 * (i, i) pairs and the twelve (i, 11 - i) pairs. */
#define NRP 24

/* 2 x 144 + 2 x 16 + 4 x 144 x 3 + 4 x 24 x 4 + 4 x 6 x 2. */
#define CGOV_CASES (2 * NOPS * NOPS + 2 * NCB + 4 * NOPS * NOPS * NRTI \
                    + 4 * NRP * NRTR + 4 * NX * 2)

static void cgov_cases(void)
{
    static const unsigned int CARRY[2] = { W_CG, W_BG };
    static const unsigned int EXT[4] = { W_ADDX, W_SFX, W_CGX, W_BGX };
    unsigned int f, i, j, k;

    /* Class 5: every ordered pair of the shared operand set for cg and
     * bg, then the dedicated unsigned edges. */
    for (f = 0; f < 2; f++)
        for (i = 0; i < NOPS; i++)
            for (j = 0; j < NOPS; j++)
                CASE(CARRY[f], &OPSET[i], &OPSET[j], &ZERO, &ZERO);
    for (f = 0; f < 2; f++)
        for (k = 0; k < NCB; k++)
            CASE(CARRY[f], &CB[CB_PAIRS[k][0]], &CB[CB_PAIRS[k][1]],
                 &ZERO, &ZERO);

    /* Class 6: every ordered pair with three carry or borrow inputs, for
     * the four forms that read RT. */
    for (f = 0; f < 4; f++)
        for (k = 0; k < NRTI; k++)
            for (i = 0; i < NOPS; i++)
                for (j = 0; j < NOPS; j++)
                    CASE(EXT[f], &OPSET[i], &OPSET[j], &ZERO, &RT_IN[k]);

    /* Class 7: the same forms with reserved bits set in the RT input. */
    for (f = 0; f < 4; f++)
        for (k = 0; k < NRTR; k++)
            for (i = 0; i < NRP; i++) {
                unsigned int a = i % NOPS;
                unsigned int b = i < NOPS ? a : NOPS - 1 - a;
                CASE(EXT[f], &OPSET[a], &OPSET[b], &ZERO, &RT_RSVD[k]);
            }

    /* Class 8: the input bit decides the carry-out. */
    for (f = 0; f < 4; f++)
        for (k = 0; k < NX; k++) {
            CASE(EXT[f], &X[X_PAIRS[k][0]], &X[X_PAIRS[k][1]], &ZERO,
                 &RT_IN[0]);
            CASE(EXT[f], &X[X_PAIRS[k][0]], &X[X_PAIRS[k][1]], &ZERO,
                 &RT_IN[1]);
        }
}
