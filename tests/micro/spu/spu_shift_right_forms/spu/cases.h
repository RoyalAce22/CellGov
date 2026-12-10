/* Cases for spu_shift_right_forms.
 *
 * These forms take the two's complement of the count: the shift is
 * (0 - count) modulo a power of two, and a shift at or past the element
 * width gives zero for the logical forms or the sign bit in every bit
 * for the algebraic ones [SPU-ISA p:136] [SPU-ISA p:145].
 *
 * Instruction words are built here, not assembled, so that every value
 * of the 7-bit immediate field can be reached; the register fields are
 * the ones spu/runner.S pins. The formats are
 *
 *   RR  [SPU-ISA p:28]  OP[0:10] RB[11:17] RA[18:24] RT[25:31]
 *   RI7 [SPU-ISA p:28]  OP[0:10] I7[11:17] RA[18:24] RT[25:31]
 *
 * and every opcode below is the one spu-as emits for the mnemonic with
 * these register operands.
 */

#define CGOV_RA 70u
#define CGOV_RB 71u
#define CGOV_RC 72u
#define CGOV_RT 73u

#define W_RR(op)     (((op) << 21) | (CGOV_RB << 14) | (CGOV_RA << 7) | CGOV_RT)
#define W_RI7(op, i) (((op) << 21) | (((i) & 0x7Fu) << 14) | (CGOV_RA << 7) | CGOV_RT)

#define W_ROTHM     W_RR(0x05Du)   /* rothm     rt,ra,rb [SPU-ISA p:136] */
#define W_ROTM      W_RR(0x059u)   /* rotm      rt,ra,rb [SPU-ISA p:138] */
#define W_ROTMAH    W_RR(0x05Eu)   /* rotmah    rt,ra,rb [SPU-ISA p:145] */
#define W_ROTMA     W_RR(0x05Au)   /* rotma     rt,ra,rb [SPU-ISA p:147] */
#define W_ROTQMBI   W_RR(0x1D9u)   /* rotqmbi   rt,ra,rb [SPU-ISA p:143] */
#define W_ROTQMBY   W_RR(0x1DDu)   /* rotqmby   rt,ra,rb [SPU-ISA p:140] */
#define W_ROTQMBYBI W_RR(0x1CDu)   /* rotqmbybi rt,ra,rb [SPU-ISA p:142] */

/* The logical immediate forms, by opcode: rothmi, rotmi, rotqmbii and
 * rotqmbyi [SPU-ISA p:137] [SPU-ISA p:139] [SPU-ISA p:144]
 * [SPU-ISA p:141]. */
#define NI7L 4
static const unsigned short I7L[NI7L] = { 0x07Du, 0x079u, 0x1F9u, 0x1FDu };

/* The algebraic immediate forms: rotmahi and rotmai [SPU-ISA p:146]
 * [SPU-ISA p:148]. */
#define NI7A 2
static const unsigned short I7A[NI7A] = { 0x07Eu, 0x07Au };

static const cgq ZERO = {{ 0u, 0u, 0u, 0u }};

/* The RA quadwords of this test: each has sixteen distinct bytes, so a
 * result that takes a byte from the wrong place shows, and together they
 * have element sign bits both set and clear, which the algebraic forms
 * need. SHA[3] walks a single bit down the quadword, which names the
 * shift distance in the result. */
#define NSHA 4
static const cgq SHA[NSHA] = {
    {{ 0x0F1E2D3Cu, 0x4B5A6978u, 0x8796A5B4u, 0xC3D2E1F0u }},
    {{ 0x00112233u, 0x44556677u, 0x8899AABBu, 0xCCDDEEFFu }},
    {{ 0x80010203u, 0x7F040506u, 0xFF070809u, 0x000A0B0Cu }},
    {{ 0xFF80C040u, 0x20100804u, 0x02017F3Fu, 0x1F0F0705u }},
};

/* Quadwords for the algebraic immediate forms: mixed signs, every
 * element's sign bit set, and every element's sign bit clear. */
#define NASIGN 3
static const cgq ASIGN[NASIGN] = {
    {{ 0x0F1E2D3Cu, 0x4B5A6978u, 0x8796A5B4u, 0xC3D2E1F0u }},
    {{ 0x80008000u, 0x80008000u, 0x80008000u, 0x80008000u }},
    {{ 0x7FFF7FFFu, 0x7FFF7FFFu, 0x7FFF7FFFu, 0x7FFF7FFFu }},
};

/* Patterns for the bits a count field ignores. */
#define NGARB 4
static const unsigned int GARB[NGARB] = {
    0xFFFFFFFFu, 0xAAAAAAAAu, 0x55555555u, 0x12345678u
};

/* A count quadword whose halfword h holds (base + h) & mask, with the
 * bits outside the mask taken from rest. */
static cgq hw_counts(unsigned int base, unsigned int mask, unsigned int rest)
{
    cgq q;
    unsigned int j, hi, lo;

    for (j = 0; j < 4; j++) {
        hi = ((base + 2u * j) & mask) | (rest & ~mask & 0xFFFFu);
        lo = ((base + 2u * j + 1u) & mask) | (rest & ~mask & 0xFFFFu);
        q.w[j] = (hi << 16) | lo;
    }
    return q;
}

/* A count quadword whose word j holds (base + j) & mask. */
static cgq w_counts(unsigned int base, unsigned int mask, unsigned int rest)
{
    cgq q;
    unsigned int j;

    for (j = 0; j < 4; j++)
        q.w[j] = ((base + j) & mask) | (rest & ~mask);
    return q;
}

/* A count quadword for a form that reads one field of the preferred
 * word; rest fills the preferred word outside the field and the other
 * three slots, which the form ignores. */
static cgq q_count(unsigned int field, unsigned int shift, unsigned int mask,
                   unsigned int rest)
{
    cgq q;

    q.w[0] = ((field << shift) & mask) | (rest & ~mask);
    q.w[1] = rest;
    q.w[2] = rest;
    q.w[3] = rest;
    return q;
}

/* The per-element forms and the count each negates: rothm and rotmah
 * take it from the low five bits of every halfword of RB (the shift is
 * (0 - count) modulo 32), rotm and rotma from the low six bits of every
 * word (modulo 64). */
struct eform {
    unsigned int word;
    unsigned int half;             /* 1: eight halfword slots, 0: four words */
    unsigned int mask;
    unsigned int nvals;
};
#define NEF 4
static const struct eform EFORMS[NEF] = {
    { W_ROTHM,  1u, 0x1Fu, 32u },
    { W_ROTM,   0u, 0x3Fu, 64u },
    { W_ROTMAH, 1u, 0x1Fu, 32u },
    { W_ROTMA,  0u, 0x3Fu, 64u },
};

/* The quadword forms and the field each reads of the preferred word. */
struct qform {
    unsigned int word;
    unsigned int shift;
    unsigned int mask;
    unsigned int nvals;
};
#define NQF 3
static const struct qform QFORMS[NQF] = {
    { W_ROTQMBI,   0u, 0x00000007u,  8u },  /* bits 29 to 31 */
    { W_ROTQMBY,   0u, 0x0000001Fu, 32u },  /* bits 27 to 31 */
    { W_ROTQMBYBI, 3u, 0x000000F8u, 32u },  /* bits 24 to 28 */
};

/* Per-element: (4 + 16 + 4 + 16 + 4 x 4) count quadwords x 4 RA.
 * Quadword: (8 + 32 + 32 + 3 x 4) x 4 RA.
 * Immediate: 4 logical forms x 128 field values on one quadword, plus 2
 * algebraic forms x 128 x 3 quadwords. */
#define CGOV_CASES ((4 + 16 + 4 + 16 + NEF * NGARB) * NSHA \
                    + (8 + 32 + 32 + NQF * NGARB) * NSHA \
                    + NI7L * 128 + NI7A * 128 * NASIGN)

static void cgov_cases(void)
{
    cgq cnt;
    unsigned int f, r, g, c, base, slots;

    /* Class 31: every count value the field of a per-element form can
     * hold, spread over the slots of a count quadword, on four RA
     * quadwords; the sweep covers the counts whose negation is 0, 1,
     * just below, at and above the element width. Then counts whose bits
     * above the field are set, which the form ignores. Class 32 is in
     * these cases too: the four RA quadwords hold elements with the sign
     * bit set and clear. */
    for (f = 0; f < NEF; f++) {
        slots = EFORMS[f].half ? 8u : 4u;
        for (base = 0; base < EFORMS[f].nvals; base += slots) {
            cnt = EFORMS[f].half ? hw_counts(base, EFORMS[f].mask, 0u)
                                 : w_counts(base, EFORMS[f].mask, 0u);
            for (r = 0; r < NSHA; r++)
                CASE(EFORMS[f].word, &SHA[r], &cnt, &ZERO, &ZERO);
        }
        for (g = 0; g < NGARB; g++) {
            base = g * slots;
            cnt = EFORMS[f].half ? hw_counts(base, EFORMS[f].mask, GARB[g])
                                 : w_counts(base, EFORMS[f].mask, GARB[g]);
            for (r = 0; r < NSHA; r++)
                CASE(EFORMS[f].word, &SHA[r], &cnt, &ZERO, &ZERO);
        }
    }

    /* Class 33: every value of the count field of a quadword form, then
     * counts with the rest of the preferred word and the other three
     * slots nonzero, which the form ignores. */
    for (f = 0; f < NQF; f++) {
        for (c = 0; c < QFORMS[f].nvals; c++) {
            cnt = q_count(c, QFORMS[f].shift, QFORMS[f].mask, 0u);
            for (r = 0; r < NSHA; r++)
                CASE(QFORMS[f].word, &SHA[r], &cnt, &ZERO, &ZERO);
        }
        for (g = 0; g < NGARB; g++) {
            cnt = q_count(g * (QFORMS[f].nvals / 4u), QFORMS[f].shift,
                          QFORMS[f].mask, GARB[g]);
            for (r = 0; r < NSHA; r++)
                CASE(QFORMS[f].word, &SHA[r], &cnt, &ZERO, &ZERO);
        }
    }

    /* Class 34: the shared I7 classes, every one of the 128 encodings of
     * the field [SPU-ISA p:119]; the field is sign-extended before the
     * count is negated and masked, so the 64 negative encodings are an
     * edge of every form. The algebraic forms run on quadwords whose
     * element sign bits are mixed, all set and all clear. */
    for (f = 0; f < NI7L; f++)
        for (c = 0; c < 128; c++)
            CASE(W_RI7(I7L[f], c), &SHA[0], &ZERO, &ZERO, &ZERO);
    for (f = 0; f < NI7A; f++)
        for (c = 0; c < 128; c++)
            for (r = 0; r < NASIGN; r++)
                CASE(W_RI7(I7A[f], c), &ASIGN[r], &ZERO, &ZERO, &ZERO);
}
