/* Cases for spu_int_compare_forms.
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

#define W_CEQB  W_RR(0x3D0u)       /* ceqb  rt,ra,rb [SPU-ISA p:156] */
#define W_CEQH  W_RR(0x3C8u)       /* ceqh  rt,ra,rb [SPU-ISA p:158] */
#define W_CEQ   W_RR(0x3C0u)       /* ceq   rt,ra,rb [SPU-ISA p:160] */
#define W_CGTB  W_RR(0x250u)       /* cgtb  rt,ra,rb [SPU-ISA p:162] */
#define W_CGTH  W_RR(0x248u)       /* cgth  rt,ra,rb [SPU-ISA p:164] */
#define W_CGT   W_RR(0x240u)       /* cgt   rt,ra,rb [SPU-ISA p:166] */
#define W_CLGTB W_RR(0x2D0u)       /* clgtb rt,ra,rb [SPU-ISA p:168] */
#define W_CLGTH W_RR(0x2C8u)       /* clgth rt,ra,rb [SPU-ISA p:170] */
#define W_CLGT  W_RR(0x2C0u)       /* clgt  rt,ra,rb [SPU-ISA p:172] */

/* The shared operand set: 12 quadwords that hold, in some slot and for
 * the byte, halfword and word element widths, zero, one, a small
 * positive value, all ones, a small negative value, the most positive
 * and most negative signed element, the most negative plus one, an
 * element whose low half is all ones and an element whose high half is
 * set and low half is zero. OPSET[3], [4], [6], [9], [10] and [11] have
 * four slots that differ from each other; OPSET[10] and OPSET[11] have
 * sixteen distinct bytes.
 *
 * The ordered pairs of this set hold what class 35 asks for: equal
 * elements (the pairs (i, i)), elements that differ by one in each
 * direction (OPSET[0] with OPSET[1], OPSET[4] with itself slot by
 * slot), and pairs where the signed and the unsigned order disagree
 * (OPSET[4] or OPSET[8], whose elements have the sign bit set, against
 * OPSET[1] or OPSET[3], whose elements do not). */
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

/* The immediate forms and the width of the element each compares: the
 * byte forms take the low 8 bits of the field, the halfword forms
 * sign-extend it to 16 bits and the word forms to 32 bits. */
#define IW_BYTE 0u
#define IW_HALF 1u
#define IW_WORD 2u
struct iform {
    unsigned short op;
    unsigned char width;
};
#define NIF 9
static const struct iform IFORMS[NIF] = {
    { 0x7Eu, IW_BYTE },            /* ceqbi  rt,ra,i10 [SPU-ISA p:157] */
    { 0x4Eu, IW_BYTE },            /* cgtbi  rt,ra,i10 [SPU-ISA p:163] */
    { 0x5Eu, IW_BYTE },            /* clgtbi rt,ra,i10 [SPU-ISA p:169] */
    { 0x7Du, IW_HALF },            /* ceqhi  rt,ra,i10 [SPU-ISA p:159] */
    { 0x4Du, IW_HALF },            /* cgthi  rt,ra,i10 [SPU-ISA p:165] */
    { 0x5Du, IW_HALF },            /* clgthi rt,ra,i10 [SPU-ISA p:171] */
    { 0x7Cu, IW_WORD },            /* ceqi   rt,ra,i10 [SPU-ISA p:161] */
    { 0x4Cu, IW_WORD },            /* cgti   rt,ra,i10 [SPU-ISA p:167] */
    { 0x5Cu, IW_WORD },            /* clgti  rt,ra,i10 [SPU-ISA p:173] */
};

static cgq splat_byte(unsigned int v)
{
    cgq q;
    unsigned int w = (v & 0xFFu) * 0x01010101u;
    q.w[0] = w;
    q.w[1] = w;
    q.w[2] = w;
    q.w[3] = w;
    return q;
}

static cgq splat_half(unsigned int v)
{
    cgq q;
    unsigned int w = ((v & 0xFFFFu) << 16) | (v & 0xFFFFu);
    q.w[0] = w;
    q.w[1] = w;
    q.w[2] = w;
    q.w[3] = w;
    return q;
}

static cgq splat_word(unsigned int v)
{
    cgq q;
    q.w[0] = v;
    q.w[1] = v;
    q.w[2] = v;
    q.w[3] = v;
    return q;
}

/* The four elements of every word are v - 1, v, v + 1 and v + 2, so one
 * case sees the compare answer less, equal and greater. */
static cgq ramp_byte(unsigned int v)
{
    cgq q;
    unsigned int w = (((v - 1u) & 0xFFu) << 24) | ((v & 0xFFu) << 16)
                     | (((v + 1u) & 0xFFu) << 8) | ((v + 2u) & 0xFFu);
    q.w[0] = w;
    q.w[1] = w;
    q.w[2] = w;
    q.w[3] = w;
    return q;
}

static cgq ramp_half(unsigned int v)
{
    cgq q;
    q.w[0] = (((v - 1u) & 0xFFFFu) << 16) | (v & 0xFFFFu);
    q.w[1] = (((v + 1u) & 0xFFFFu) << 16) | ((v + 2u) & 0xFFFFu);
    q.w[2] = q.w[0];
    q.w[3] = q.w[1];
    return q;
}

static cgq ramp_word(unsigned int v)
{
    cgq q;
    q.w[0] = v - 1u;
    q.w[1] = v;
    q.w[2] = v + 1u;
    q.w[3] = v + 2u;
    return q;
}

/* 9 x 144 register pairs + 9 x 8 x (12 + 4) immediate cases. */
#define CGOV_CASES (NIF * NOPS * NOPS + NIF * NI10 * (NOPS + 4))

static void cgov_cases(void)
{
    static const unsigned int RR_FORMS[NIF] = {
        W_CEQB, W_CEQH, W_CEQ, W_CGTB, W_CGTH, W_CGT, W_CLGTB, W_CLGTH, W_CLGT
    };
    cgq t[4];
    unsigned int f, i, j, k;

    /* Class 35: every ordered pair of the shared operand set. */
    for (f = 0; f < NIF; f++)
        for (i = 0; i < NOPS; i++)
            for (j = 0; j < NOPS; j++)
                CASE(RR_FORMS[f], &OPSET[i], &OPSET[j], &ZERO, &ZERO);

    /* Class 36: the shared I10 classes on the shared set and on four
     * quadwords built from the extended immediate: elements equal to
     * it, one above, one below, and a quadword whose elements run from
     * one below to two above. The unsigned forms see the same extended
     * value as an unsigned number. */
    for (f = 0; f < NIF; f++)
        for (k = 0; k < NI10; k++) {
            unsigned int v = I10[k];
            unsigned int word = W_RI10(IFORMS[f].op, v);
            unsigned int ext;

            if (IFORMS[f].width == IW_BYTE) {
                ext = v & 0xFFu;
                t[0] = splat_byte(ext);
                t[1] = splat_byte(ext + 1u);
                t[2] = splat_byte(ext - 1u);
                t[3] = ramp_byte(ext);
            } else if (IFORMS[f].width == IW_HALF) {
                ext = (v & 0x200u) ? (v | 0xFC00u) : v;
                t[0] = splat_half(ext);
                t[1] = splat_half(ext + 1u);
                t[2] = splat_half(ext - 1u);
                t[3] = ramp_half(ext);
            } else {
                ext = (v & 0x200u) ? (v | 0xFFFFFC00u) : v;
                t[0] = splat_word(ext);
                t[1] = splat_word(ext + 1u);
                t[2] = splat_word(ext - 1u);
                t[3] = ramp_word(ext);
            }

            for (i = 0; i < NOPS; i++)
                CASE(word, &OPSET[i], &ZERO, &ZERO, &ZERO);
            for (i = 0; i < 4; i++)
                CASE(word, &t[i], &ZERO, &ZERO, &ZERO);
        }
}
