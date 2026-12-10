/* Cases for spu_lane_bit_forms.
 *
 * Instruction words are built here, not assembled; the register fields
 * are the ones spu/runner.S pins. The formats are
 *
 *   RR  [SPU-ISA p:28]  OP[0:10] RB[11:17] RA[18:24] RT[25:31]
 *   RRR [SPU-ISA p:28]  OP[0:3]  RT[4:10]  RB[11:17] RA[18:24] RC[25:31]
 *
 * and every opcode below is the one spu-as emits for the mnemonic with
 * these register operands. A one-source form (clz, cntb, the fsm and gb
 * families, the sign extends) carries RB = 0, the reserved field value
 * spu-as emits; the record shows its unused RB input quadword as zero.
 */

#define CGOV_RA 70u
#define CGOV_RB 71u
#define CGOV_RC 72u
#define CGOV_RT 73u

#define W_RR(op)  (((op) << 21) | (CGOV_RB << 14) | (CGOV_RA << 7) | CGOV_RT)
#define W_R1(op)  (((op) << 21) | (CGOV_RA << 7) | CGOV_RT)
#define W_RRR(op) (((op) << 28) | (CGOV_RT << 21) | (CGOV_RB << 14) \
                   | (CGOV_RA << 7) | CGOV_RC)

#define W_CLZ   W_R1(0x2A5u)       /* clz   rt,ra [SPU-ISA p:83] */
#define W_CNTB  W_R1(0x2B4u)       /* cntb  rt,ra [SPU-ISA p:84] */
#define W_FSMB  W_R1(0x1B6u)       /* fsmb  rt,ra [SPU-ISA p:85] */
#define W_FSMH  W_R1(0x1B5u)       /* fsmh  rt,ra [SPU-ISA p:86] */
#define W_FSM   W_R1(0x1B4u)       /* fsm   rt,ra [SPU-ISA p:87] */
#define W_GBB   W_R1(0x1B2u)       /* gbb   rt,ra [SPU-ISA p:88] */
#define W_GBH   W_R1(0x1B1u)       /* gbh   rt,ra [SPU-ISA p:89] */
#define W_GB    W_R1(0x1B0u)       /* gb    rt,ra [SPU-ISA p:90] */
#define W_XSBH  W_R1(0x2B6u)       /* xsbh  rt,ra [SPU-ISA p:94] */
#define W_XSHW  W_R1(0x2AEu)       /* xshw  rt,ra [SPU-ISA p:95] */
#define W_XSWD  W_R1(0x2A6u)       /* xswd  rt,ra [SPU-ISA p:96] */
#define W_AVGB  W_RR(0x0D3u)       /* avgb  rt,ra,rb [SPU-ISA p:91] */
#define W_ABSDB W_RR(0x053u)       /* absdb rt,ra,rb [SPU-ISA p:92] */
#define W_SUMB  W_RR(0x253u)       /* sumb  rt,ra,rb [SPU-ISA p:93] */
#define W_SELB  W_RRR(0x8u)        /* selb  rt,ra,rb,rc [SPU-ISA p:115] */
#define W_SHUFB W_RRR(0xBu)        /* shufb rt,ra,rb,rc [SPU-ISA p:116] */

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

/* Class 19: bytes with every count of ones from 0 to 8 (CNTB_IN[0]),
 * then other patterns of the same counts. */
#define NCNTB 6
static const cgq CNTB_IN[NCNTB] = {
    {{ 0x00010307u, 0x0F1F3F7Fu, 0xFF000103u, 0x070F1F3Fu }},
    {{ 0x8040C0A5u, 0x5AF00F69u, 0x96E77E3Cu, 0xC38118FFu }},
    {{ 0x00010203u, 0x04050607u, 0x08090A0Bu, 0x0C0D0E0Fu }},
    {{ 0xF0F1F2F3u, 0xF4F5F6F7u, 0xF8F9FAFBu, 0xFCFDFEFFu }},
    {{ 0x55AA33CCu, 0x99661122u, 0x4488DBBDu, 0xEBBE7FFEu }},
    {{ 0xFFFFFFFFu, 0x00000000u, 0xFF00FF00u, 0x00FF00FFu }},
};

/* Class 20: sources whose preferred slot has bits above the used field
 * set and whose other three slots are nonzero. FSMG[3] has a zero field
 * with everything above it set. */
#define NFSMG 4
static const cgq FSMG[NFSMG] = {
    {{ 0xFFFFFF5Au, 0xFFFFFFFFu, 0x12345678u, 0x9ABCDEF0u }},
    {{ 0xFFFF00A5u, 0xFFFFFFFFu, 0xFFFFFFFFu, 0xFFFFFFFFu }},
    {{ 0x123456A3u, 0x00000001u, 0x80000000u, 0xFFFFFFFFu }},
    {{ 0xFFFF0000u, 0xFFFFFFFFu, 0xFFFFFFFFu, 0xFFFFFFFFu }},
};

/* Class 22: unsigned byte operands. B[0] and B[1] are 0x00 and 0xFF
 * bytes, B[2] and B[3] differ from them by one, B[4] and B[5] straddle
 * 0x7F and 0x80, and B[6] and B[7] have byte sums that differ from word
 * to word, which sumb needs. */
#define NB 8
static const cgq B[NB] = {
    {{ 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u }},
    {{ 0xFFFFFFFFu, 0xFFFFFFFFu, 0xFFFFFFFFu, 0xFFFFFFFFu }},
    {{ 0x01010101u, 0x01010101u, 0x01010101u, 0x01010101u }},
    {{ 0xFEFEFEFEu, 0xFEFEFEFEu, 0xFEFEFEFEu, 0xFEFEFEFEu }},
    {{ 0x7F807F80u, 0x7F807F80u, 0x7F807F80u, 0x7F807F80u }},
    {{ 0x80818081u, 0x80818081u, 0x80818081u, 0x80818081u }},
    {{ 0x00010203u, 0x04050607u, 0x08090A0Bu, 0x0C0D0E0Fu }},
    {{ 0xFFFEFDFCu, 0xFBFAF9F8u, 0xF7F6F5F4u, 0xF3F2F1F0u }},
};

/* Class 23: sources for the sign extends whose element has the sign bit
 * set and clear, and whose bits the form overwrites differ from the
 * extension. */
#define NXS 6
static const cgq XS[NXS] = {
    {{ 0x00000000u, 0xFFFFFFFFu, 0x00FF00FFu, 0xFF00FF00u }},
    {{ 0x017F0180u, 0x7F017F81u, 0xFF7FFF80u, 0x807F8080u }},
    {{ 0x00008000u, 0x00007FFFu, 0xFFFF8000u, 0xFFFF7FFFu }},
    {{ 0x7FFFFFFFu, 0x80000000u, 0x0000FFFFu, 0xFFFF0000u }},
    {{ 0x12345678u, 0x9ABCDEF0u, 0x0F0FF0F0u, 0xF0F00F0Fu }},
    {{ 0x00000001u, 0x000000FFu, 0x0000007Fu, 0x00000080u }},
};

/* Class 24: selb masks, all zero, all ones, alternating bits, and one
 * whose bytes differ. */
#define NSEL 4
static const cgq SEL_MASK[NSEL] = {
    {{ 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u }},
    {{ 0xFFFFFFFFu, 0xFFFFFFFFu, 0xFFFFFFFFu, 0xFFFFFFFFu }},
    {{ 0xAAAAAAAAu, 0xAAAAAAAAu, 0xAAAAAAAAu, 0xAAAAAAAAu }},
    {{ 0xFF00F00Fu, 0x0F0F55AAu, 0x0000FFFFu, 0x3C3CC3C3u }},
};

/* Classes 25 to 27: shufb sources holding 32 distinct bytes, so that
 * every control index names a byte that appears nowhere else. */
static const cgq SHUF_A = {{ 0x00010203u, 0x04050607u, 0x08090A0Bu, 0x0C0D0E0Fu }};
static const cgq SHUF_B = {{ 0x10111213u, 0x14151617u, 0x18191A1Bu, 0x1C1D1E1Fu }};

static void set_byte(cgq *q, unsigned int i, unsigned int v)
{
    unsigned int s = 8u * (3u - (i & 3u));
    q->w[i >> 2] = (q->w[i >> 2] & ~(0xFFu << s)) | ((v & 0xFFu) << s);
}

static cgq byte_splat(unsigned int v)
{
    cgq q;
    unsigned int w = (v & 0xFFu) * 0x01010101u;
    q.w[0] = w;
    q.w[1] = w;
    q.w[2] = w;
    q.w[3] = w;
    return q;
}

/* 17 clz + 6 cntb + (22 + 14 + 10) fsm + (36 + 20 + 12) gb
 * + 3 x (144 + 64) byte pairs + 3 x 6 sign extends + 144 x 4 selb
 * + (32 + 4 + 8 + 12) shufb. */
#define CGOV_CASES (17 + NCNTB + 46 + 68 + 3 * (NOPS * NOPS + NB * NB) \
                    + 3 * NXS + NOPS * NOPS * NSEL + 56)

static void cgov_cases(void)
{
    static const unsigned int BYTE_FORMS[3] = { W_AVGB, W_ABSDB, W_SUMB };
    static const unsigned int XS_FORMS[3] = { W_XSBH, W_XSHW, W_XSWD };
    cgq q, c;
    unsigned int f, i, j, k, p;

    /* Class 18: a word with its leading one at each of the 32 bit
     * positions, first with zeros below it and then with every lower
     * bit set, and a zero word. */
    for (k = 0; k < 8; k++) {
        for (j = 0; j < 4; j++)
            q.w[j] = 1u << (31u - (4u * k + j));
        CASE(W_CLZ, &q, &ZERO, &ZERO, &ZERO);
    }
    for (k = 0; k < 8; k++) {
        for (j = 0; j < 4; j++) {
            unsigned int b = 31u - (4u * k + j);
            q.w[j] = (1u << b) | ((1u << b) - 1u);
        }
        CASE(W_CLZ, &q, &ZERO, &ZERO, &ZERO);
    }
    CASE(W_CLZ, &ZERO, &ZERO, &ZERO, &ZERO);

    /* Class 19. */
    for (i = 0; i < NCNTB; i++)
        CASE(W_CNTB, &CNTB_IN[i], &ZERO, &ZERO, &ZERO);

    /* Class 20: each source bit of the used field on its own, all of
     * them, none of them, then the ignored bits. */
    for (i = 0; i < 16; i++) {
        q = ZERO;
        q.w[0] = 1u << i;
        CASE(W_FSMB, &q, &ZERO, &ZERO, &ZERO);
    }
    q = ZERO;
    q.w[0] = 0xFFFFu;
    CASE(W_FSMB, &q, &ZERO, &ZERO, &ZERO);
    CASE(W_FSMB, &ZERO, &ZERO, &ZERO, &ZERO);
    for (i = 0; i < NFSMG; i++)
        CASE(W_FSMB, &FSMG[i], &ZERO, &ZERO, &ZERO);

    for (i = 0; i < 8; i++) {
        q = ZERO;
        q.w[0] = 1u << i;
        CASE(W_FSMH, &q, &ZERO, &ZERO, &ZERO);
    }
    q = ZERO;
    q.w[0] = 0xFFu;
    CASE(W_FSMH, &q, &ZERO, &ZERO, &ZERO);
    CASE(W_FSMH, &ZERO, &ZERO, &ZERO, &ZERO);
    for (i = 0; i < NFSMG; i++)
        CASE(W_FSMH, &FSMG[i], &ZERO, &ZERO, &ZERO);

    for (i = 0; i < 4; i++) {
        q = ZERO;
        q.w[0] = 1u << i;
        CASE(W_FSM, &q, &ZERO, &ZERO, &ZERO);
    }
    q = ZERO;
    q.w[0] = 0xFu;
    CASE(W_FSM, &q, &ZERO, &ZERO, &ZERO);
    CASE(W_FSM, &ZERO, &ZERO, &ZERO, &ZERO);
    for (i = 0; i < NFSMG; i++)
        CASE(W_FSM, &FSMG[i], &ZERO, &ZERO, &ZERO);

    /* Class 21: each gathered bit on its own with the other bits of
     * every element clear, then again with them set, then all of the
     * gathered bits and none, in both surroundings. */
    for (i = 0; i < 16; i++) {
        q = ZERO;
        set_byte(&q, i, 0x01u);
        CASE(W_GBB, &q, &ZERO, &ZERO, &ZERO);
    }
    for (i = 0; i < 16; i++) {
        q = byte_splat(0xFEu);
        set_byte(&q, i, 0xFFu);
        CASE(W_GBB, &q, &ZERO, &ZERO, &ZERO);
    }
    q = byte_splat(0x01u);
    CASE(W_GBB, &q, &ZERO, &ZERO, &ZERO);
    q = byte_splat(0xFFu);
    CASE(W_GBB, &q, &ZERO, &ZERO, &ZERO);
    CASE(W_GBB, &ZERO, &ZERO, &ZERO, &ZERO);
    q = byte_splat(0xFEu);
    CASE(W_GBB, &q, &ZERO, &ZERO, &ZERO);

    for (i = 0; i < 8; i++) {
        q = ZERO;
        q.w[i >> 1] = (i & 1u) ? 0x00000001u : 0x00010000u;
        CASE(W_GBH, &q, &ZERO, &ZERO, &ZERO);
    }
    for (i = 0; i < 8; i++) {
        for (j = 0; j < 4; j++)
            q.w[j] = 0xFFFEFFFEu;
        q.w[i >> 1] = (i & 1u) ? 0xFFFEFFFFu : 0xFFFFFFFEu;
        CASE(W_GBH, &q, &ZERO, &ZERO, &ZERO);
    }
    for (j = 0; j < 4; j++)
        q.w[j] = 0x00010001u;
    CASE(W_GBH, &q, &ZERO, &ZERO, &ZERO);
    q = byte_splat(0xFFu);
    CASE(W_GBH, &q, &ZERO, &ZERO, &ZERO);
    CASE(W_GBH, &ZERO, &ZERO, &ZERO, &ZERO);
    for (j = 0; j < 4; j++)
        q.w[j] = 0xFFFEFFFEu;
    CASE(W_GBH, &q, &ZERO, &ZERO, &ZERO);

    for (i = 0; i < 4; i++) {
        q = ZERO;
        q.w[i] = 0x00000001u;
        CASE(W_GB, &q, &ZERO, &ZERO, &ZERO);
    }
    for (i = 0; i < 4; i++) {
        for (j = 0; j < 4; j++)
            q.w[j] = 0xFFFFFFFEu;
        q.w[i] = 0xFFFFFFFFu;
        CASE(W_GB, &q, &ZERO, &ZERO, &ZERO);
    }
    for (j = 0; j < 4; j++)
        q.w[j] = 0x00000001u;
    CASE(W_GB, &q, &ZERO, &ZERO, &ZERO);
    q = byte_splat(0xFFu);
    CASE(W_GB, &q, &ZERO, &ZERO, &ZERO);
    CASE(W_GB, &ZERO, &ZERO, &ZERO, &ZERO);
    for (j = 0; j < 4; j++)
        q.w[j] = 0xFFFFFFFEu;
    CASE(W_GB, &q, &ZERO, &ZERO, &ZERO);

    /* Class 22: every ordered pair of the shared set and of the
     * unsigned byte operands. */
    for (f = 0; f < 3; f++) {
        for (i = 0; i < NOPS; i++)
            for (j = 0; j < NOPS; j++)
                CASE(BYTE_FORMS[f], &OPSET[i], &OPSET[j], &ZERO, &ZERO);
        for (i = 0; i < NB; i++)
            for (j = 0; j < NB; j++)
                CASE(BYTE_FORMS[f], &B[i], &B[j], &ZERO, &ZERO);
    }

    /* Class 23. */
    for (f = 0; f < 3; f++)
        for (i = 0; i < NXS; i++)
            CASE(XS_FORMS[f], &XS[i], &ZERO, &ZERO, &ZERO);

    /* Class 24: every ordered pair with four masks in RC. */
    for (k = 0; k < NSEL; k++)
        for (i = 0; i < NOPS; i++)
            for (j = 0; j < NOPS; j++)
                CASE(W_SELB, &OPSET[i], &OPSET[j], &SEL_MASK[k], &ZERO);

    /* Class 25: every index 0 to 31 in every result byte position. Over
     * the 32 cases, byte position p takes the index (p + k) mod 32. */
    for (k = 0; k < 32; k++) {
        c = ZERO;
        for (p = 0; p < 16; p++)
            set_byte(&c, p, (p + k) & 31u);
        CASE(W_SHUFB, &SHUF_A, &SHUF_B, &c, &ZERO);
    }
    for (k = 0; k < 4; k++) {
        static const unsigned char SOME[4] = { 0, 7, 16, 25 };
        c = ZERO;
        for (p = 0; p < 16; p++)
            set_byte(&c, p, (p + SOME[k]) & 31u);
        CASE(W_SHUFB, &OPSET[10], &OPSET[11], &c, &ZERO);
    }

    /* Class 26: plain indexes with bits 5 and 6 of the control byte
     * set, which the form ignores. */
    for (k = 0; k < 8; k++) {
        c = ZERO;
        for (p = 0; p < 16; p++)
            set_byte(&c, p, ((p + 2u * k) & 31u) | 0x60u);
        CASE(W_SHUFB, &SHUF_A, &SHUF_B, &c, &ZERO);
    }

    /* Class 27: the three special patterns with several values of their
     * x bits, mixed with plain indexes in one control quadword. */
    for (k = 0; k < 12; k++) {
        c = ZERO;
        for (p = 0; p < 4; p++) {
            set_byte(&c, p, (k + p) & 31u);
            set_byte(&c, 4u + p, 0x80u | ((5u * k + p) & 0x3Fu));
            set_byte(&c, 8u + p, 0xC0u | ((3u * k + p) & 0x1Fu));
            set_byte(&c, 12u + p, 0xE0u | ((7u * k + p) & 0x1Fu));
        }
        CASE(W_SHUFB, &SHUF_A, &SHUF_B, &c, &ZERO);
    }
}
