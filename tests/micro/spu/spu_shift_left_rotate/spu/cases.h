/* Cases for spu_shift_left_rotate.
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

#define W_SHLH     W_RR(0x05Fu)    /* shlh     rt,ra,rb [SPU-ISA p:118] */
#define W_SHL      W_RR(0x05Bu)    /* shl      rt,ra,rb [SPU-ISA p:120] */
#define W_ROTH     W_RR(0x05Cu)    /* roth     rt,ra,rb [SPU-ISA p:127] */
#define W_ROT      W_RR(0x058u)    /* rot      rt,ra,rb [SPU-ISA p:129] */
#define W_SHLQBI   W_RR(0x1DBu)    /* shlqbi   rt,ra,rb [SPU-ISA p:122] */
#define W_SHLQBY   W_RR(0x1DFu)    /* shlqby   rt,ra,rb [SPU-ISA p:124] */
#define W_SHLQBYBI W_RR(0x1CFu)    /* shlqbybi rt,ra,rb [SPU-ISA p:126] */
#define W_ROTQBI   W_RR(0x1D8u)    /* rotqbi   rt,ra,rb [SPU-ISA p:134] */
#define W_ROTQBY   W_RR(0x1DCu)    /* rotqby   rt,ra,rb [SPU-ISA p:131] */
#define W_ROTQBYBI W_RR(0x1CCu)    /* rotqbybi rt,ra,rb [SPU-ISA p:133] */

/* The immediate forms, by opcode: shlhi, shli, shlqbii, shlqbyi, rothi,
 * roti, rotqbii and rotqbyi [SPU-ISA p:119] [SPU-ISA p:121]
 * [SPU-ISA p:123] [SPU-ISA p:125] [SPU-ISA p:128] [SPU-ISA p:130]
 * [SPU-ISA p:135] [SPU-ISA p:132]. */
#define NI7F 8
static const unsigned short I7OPS[NI7F] = {
    0x07Fu, 0x07Bu, 0x1FBu, 0x1FFu, 0x07Cu, 0x078u, 0x1F8u, 0x1FCu
};

static const cgq ZERO = {{ 0u, 0u, 0u, 0u }};

/* The RA quadwords of this test: each has sixteen distinct bytes, so a
 * result that takes a byte from the wrong place shows, and together they
 * have element sign bits both set and clear. SHA[3] walks a single bit
 * down the quadword, which names the shift distance in the result. */
#define NSHA 4
static const cgq SHA[NSHA] = {
    {{ 0x0F1E2D3Cu, 0x4B5A6978u, 0x8796A5B4u, 0xC3D2E1F0u }},
    {{ 0x00112233u, 0x44556677u, 0x8899AABBu, 0xCCDDEEFFu }},
    {{ 0x80010203u, 0x7F040506u, 0xFF070809u, 0x000A0B0Cu }},
    {{ 0xFF80C040u, 0x20100804u, 0x02017F3Fu, 0x1F0F0705u }},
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

/* The per-element forms and the count field each reads: shlh and roth
 * take the count from the low bits of every halfword of RB, shl and rot
 * from the low bits of every word. */
struct eform {
    unsigned int word;
    unsigned int half;             /* 1: eight halfword slots, 0: four words */
    unsigned int mask;
    unsigned int nvals;
};
#define NEF 4
static const struct eform EFORMS[NEF] = {
    { W_SHLH, 1u, 0x1Fu, 32u },    /* bits 11 to 15 of each halfword */
    { W_SHL,  0u, 0x3Fu, 64u },    /* bits 26 to 31 of each word */
    { W_ROTH, 1u, 0x0Fu, 16u },    /* bits 12 to 15 of each halfword */
    { W_ROT,  0u, 0x1Fu, 32u },    /* bits 27 to 31 of each word */
};

/* The quadword forms and the field each reads of the preferred word. */
struct qform {
    unsigned int word;
    unsigned int shift;
    unsigned int mask;
    unsigned int nvals;
};
#define NQF 6
static const struct qform QFORMS[NQF] = {
    { W_SHLQBI,   0u, 0x00000007u,  8u },  /* bits 29 to 31 */
    { W_SHLQBY,   0u, 0x0000001Fu, 32u },  /* bits 27 to 31 */
    { W_SHLQBYBI, 3u, 0x000000F8u, 32u },  /* bits 24 to 28 */
    { W_ROTQBI,   0u, 0x00000007u,  8u },  /* bits 29 to 31 */
    { W_ROTQBY,   0u, 0x0000000Fu, 16u },  /* bits 28 to 31 */
    { W_ROTQBYBI, 3u, 0x00000078u, 16u },  /* bits 25 to 28 */
};

/* Per-element: (4 + 16 + 2 + 8 + 4 x 4) count quadwords x 4 RA.
 * Quadword: (8 + 32 + 32 + 8 + 16 + 16 + 6 x 4) x 4 RA.
 * Immediate: 8 forms x 128 field values. */
#define CGOV_CASES ((4 + 16 + 2 + 8 + NEF * NGARB) * NSHA \
                    + (8 + 32 + 32 + 8 + 16 + 16 + NQF * NGARB) * NSHA \
                    + NI7F * 128)

static void cgov_cases(void)
{
    cgq cnt;
    unsigned int f, r, g, c, base, slots;

    /* Class 28: every count value the field of a per-element form can
     * hold, spread over the slots of a count quadword, on four RA
     * quadwords; then counts whose bits above the field are set, which
     * the form ignores. For shlh and shl the sweep covers the counts at
     * the element width and just below and above it. */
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

    /* Class 29: every value of the count field of a quadword form, then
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

    /* Class 30: the shared I7 classes, every one of the 128 encodings of
     * the field [SPU-ISA p:119]. The field is sign-extended before the
     * count is masked, so the 64 negative encodings are an edge of every
     * form. SHA[0] has sixteen distinct bytes and four slots that differ
     * from each other. */
    for (f = 0; f < NI7F; f++)
        for (c = 0; c < 128; c++)
            CASE(W_RI7(I7OPS[f], c), &SHA[0], &ZERO, &ZERO, &ZERO);
}
