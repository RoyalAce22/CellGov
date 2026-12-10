/* Cases for spu_logical_forms.
 *
 * Instruction words are built here, not assembled, so that every
 * immediate field value can be reached; the register fields are the
 * ones spu/runner.S pins. The formats are
 *
 *   RR   [SPU-ISA p:28]  OP[0:10]  RB[11:17] RA[18:24] RT[25:31]
 *   RI10 [SPU-ISA p:29]  OP[0:7]   I10[8:17] RA[18:24] RT[25:31]
 *
 * and every opcode below is the one spu-as emits for the mnemonic with
 * these register operands. orx has one source, so its RB field is zero,
 * which is what spu-as emits for the reserved field; the record shows
 * the unused RB input quadword as zero.
 */

#define CGOV_RA 70u
#define CGOV_RB 71u
#define CGOV_RC 72u
#define CGOV_RT 73u

#define W_RR(op)      (((op) << 21) | (CGOV_RB << 14) | (CGOV_RA << 7) | CGOV_RT)
#define W_R1(op)      (((op) << 21) | (CGOV_RA << 7) | CGOV_RT)
#define W_RI10(op, i) (((op) << 24) | (((i) & 0x3FFu) << 14) | (CGOV_RA << 7) | CGOV_RT)

#define W_AND  W_RR(0x0C1u)        /* and  rt,ra,rb [SPU-ISA p:97] */
#define W_ANDC W_RR(0x2C1u)        /* andc rt,ra,rb [SPU-ISA p:98] */
#define W_OR   W_RR(0x041u)        /* or   rt,ra,rb [SPU-ISA p:102] */
#define W_ORC  W_RR(0x2C9u)        /* orc  rt,ra,rb [SPU-ISA p:103] */
#define W_XOR  W_RR(0x241u)        /* xor  rt,ra,rb [SPU-ISA p:108] */
#define W_NAND W_RR(0x0C9u)        /* nand rt,ra,rb [SPU-ISA p:112] */
#define W_NOR  W_RR(0x049u)        /* nor  rt,ra,rb [SPU-ISA p:113] */
#define W_EQV  W_RR(0x249u)        /* eqv  rt,ra,rb [SPU-ISA p:114] */
#define W_ORX  W_R1(0x1F0u)        /* orx  rt,ra    [SPU-ISA p:107] */

#define W_ANDBI(i) W_RI10(0x16u, (i))  /* andbi rt,ra,i10 [SPU-ISA p:99] */
#define W_ORBI(i)  W_RI10(0x06u, (i))  /* orbi  rt,ra,i10 [SPU-ISA p:104] */
#define W_XORBI(i) W_RI10(0x46u, (i))  /* xorbi rt,ra,i10 [SPU-ISA p:109] */
#define W_ANDHI(i) W_RI10(0x15u, (i))  /* andhi rt,ra,i10 [SPU-ISA p:100] */
#define W_ORHI(i)  W_RI10(0x05u, (i))  /* orhi  rt,ra,i10 [SPU-ISA p:105] */
#define W_XORHI(i) W_RI10(0x45u, (i))  /* xorhi rt,ra,i10 [SPU-ISA p:110] */
#define W_ANDI(i)  W_RI10(0x14u, (i))  /* andi  rt,ra,i10 [SPU-ISA p:101] */
#define W_ORI(i)   W_RI10(0x04u, (i))  /* ori   rt,ra,i10 [SPU-ISA p:106] */
#define W_XORI(i)  W_RI10(0x44u, (i))  /* xori  rt,ra,i10 [SPU-ISA p:111] */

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
 * mixed value. The byte forms ignore the two high field bits, so
 * I10[6], whose low 8 bits are zero, is their edge. */
#define NI10 8
static const unsigned short I10[NI10] = {
    0x000u, 0x001u, 0x3FFu, 0x1FFu, 0x200u, 0x080u, 0x100u, 0x155u
};

/* Class 16: quadwords for orx whose bits are spread over all four
 * words, that are nonzero only in the preferred slot, and that are
 * nonzero only outside it. */
#define NORX 8
static const cgq ORX_IN[NORX] = {
    {{ 0x00000001u, 0x00000000u, 0x00000000u, 0x00000000u }},
    {{ 0x00000000u, 0x00000001u, 0x00000000u, 0x00000000u }},
    {{ 0x00000000u, 0x00000000u, 0x00000000u, 0x80000000u }},
    {{ 0x11111111u, 0x22222222u, 0x44444444u, 0x88888888u }},
    {{ 0x00000000u, 0xFFFF0000u, 0x0000FF00u, 0x000000FFu }},
    {{ 0x80000000u, 0x00000000u, 0x00000000u, 0x00000001u }},
    {{ 0x00000000u, 0x00000000u, 0xFFFFFFFFu, 0x00000000u }},
    {{ 0x0F0F0F0Fu, 0xF0F0F0F0u, 0x00FF00FFu, 0xFF00FF00u }},
};

/* 8 x 144 + (12 + 8) orx + 9 x 8 x 12 immediates. */
#define CGOV_CASES (8 * NOPS * NOPS + NOPS + NORX + 9 * NI10 * NOPS)

static void cgov_cases(void)
{
    static const unsigned int RR_FORMS[8] = {
        W_AND, W_ANDC, W_OR, W_ORC, W_XOR, W_NAND, W_NOR, W_EQV
    };
    unsigned int f, i, k;

    /* Class 15: every ordered pair of the shared operand set. andc and
     * orc complement RB, so both orders of a pair matter. */
    for (f = 0; f < 8; f++)
        for (i = 0; i < NOPS; i++) {
            unsigned int j;
            for (j = 0; j < NOPS; j++)
                CASE(RR_FORMS[f], &OPSET[i], &OPSET[j], &ZERO, &ZERO);
        }

    /* Class 16: orx on the shared set and on the spread quadwords. */
    for (i = 0; i < NOPS; i++)
        CASE(W_ORX, &OPSET[i], &ZERO, &ZERO, &ZERO);
    for (i = 0; i < NORX; i++)
        CASE(W_ORX, &ORX_IN[i], &ZERO, &ZERO, &ZERO);

    /* Class 17: the shared I10 classes. The byte forms take the low 8
     * bits of the field, the halfword forms sign-extend it to 16 bits
     * and the word forms to 32 bits. */
    for (k = 0; k < NI10; k++) {
        unsigned int v = I10[k];
        for (i = 0; i < NOPS; i++) {
            CASE(W_ANDBI(v), &OPSET[i], &ZERO, &ZERO, &ZERO);
            CASE(W_ORBI(v), &OPSET[i], &ZERO, &ZERO, &ZERO);
            CASE(W_XORBI(v), &OPSET[i], &ZERO, &ZERO, &ZERO);
            CASE(W_ANDHI(v), &OPSET[i], &ZERO, &ZERO, &ZERO);
            CASE(W_ORHI(v), &OPSET[i], &ZERO, &ZERO, &ZERO);
            CASE(W_XORHI(v), &OPSET[i], &ZERO, &ZERO, &ZERO);
            CASE(W_ANDI(v), &OPSET[i], &ZERO, &ZERO, &ZERO);
            CASE(W_ORI(v), &OPSET[i], &ZERO, &ZERO, &ZERO);
            CASE(W_XORI(v), &OPSET[i], &ZERO, &ZERO, &ZERO);
        }
    }
}
