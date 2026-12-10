/* The case table of spu_double_pair_forms: the double-precision pair
 * forms dfa, dfs (RA minus RB) and dfm, and frds, the rounding of a
 * double to a single in the left word of each doubleword slot.
 *
 * Portable C, included by the SPU program and by the host packing
 * check. The includer provides, before including this file:
 *
 *   unsigned int cgf_instr(unsigned int kern)   the 32-bit instruction
 *                                               word of a kernel
 *   cgq cgf_run(unsigned int kern, cgq, cgq, cgq)
 *                                               run the kernel on
 *                                               ($3, $4, $5)
 *   CGF_EXPECT(kern, tag, a, b, c, r)           optional hook, empty
 *                                               in the SPU program
 *
 * A double-precision form works on each of the two doubleword slots on
 * its own [SPU-ISA p:198 s:9.2], so one case carries two independent
 * operand pairs, one per slot, and the two doublewords of RA hold
 * different values, as do the two doublewords of RB: a result taken
 * from the wrong slot shows. Over the cases of a form both slot
 * positions carry every operand of the set. The whole result quadword
 * is recorded, so for frds the right words show too.
 *
 * Case groups, in the order the program runs them:
 *
 *   class 15     every ordered pair of the shared double set, for each
 *                of dfa, dfs and dfm: 400 pairs, 200 cases a form
 *   class 16-18  the edge pairs below, for the same three forms:
 *                18 pairs, 9 cases a form
 *   class 19     frds on every value of the shared double set and on
 *                ten more that round up or down to single precision,
 *                that lie above the largest single magnitude, or below
 *                the smallest single denormal: 30 inputs, 15 cases
 *
 * 3 * (200 + 9) + 15 = 642 cases.
 */

#ifndef CGF_TABLE_H
#define CGF_TABLE_H

#include "pack.h"

/* Kernel indices. spu/ops.S lists the kernels in this order, two words
 * each: the instruction on ($3, $4), then bi $0. */
enum {
    K_DFA = 0,      /* dfa  $3,$3,$4   RA + RB          [SPU-ISA p:203] */
    K_DFS,          /* dfs  $3,$3,$4   RA - RB          [SPU-ISA p:205] */
    K_DFM,          /* dfm  $3,$3,$4   RA * RB          [SPU-ISA p:207] */
    K_FRDS,         /* frds $3,$3                       [SPU-ISA p:224] */
    K_COUNT
};

#define CGF_TAG(kern, cls) (((kern) << 16) | (cls))

/* The independent lanes of a form's result: 2 means the two doubleword
 * slots. Every form here works on the two doubleword slots. */
static unsigned char __attribute__((unused)) cgf_lanes(unsigned int kern)
{
    (void)kern;
    return 2;
}

/* Which input quadwords a form reads: bit 0 RA, bit 1 RB. */
static unsigned char __attribute__((unused)) cgf_inputs(unsigned int kern)
{
    return kern == K_FRDS ? 1 : (1 | 2);
}

/* Which input quadwords must hold a different operand in every lane. */
static unsigned char __attribute__((unused)) cgf_distinct(unsigned int kern)
{
    return kern == K_FRDS ? 1 : (1 | 2);
}

/* How many times each ordered pair of the shared double set occurs in
 * the cases of one form and class, or 0 when the group is not a full
 * ordered-pair grid. Class 15 is the grid; the edge pairs of classes 16
 * to 18 and the frds group are not. */
static unsigned int __attribute__((unused)) cgf_grid_mult(unsigned int form,
                                                          unsigned int cls)
{
    (void)form;
    return cls == 15 ? 1 : 0;
}

/* The shared double-precision operand set, 20 doubleword values, each
 * as its high and low word.
 *
 *   0,1    positive and negative zero
 *   2,3,4  one, minus one and a power of two above one
 *   5,6    a positive and a negative value below one in magnitude
 *   7,8    a positive and a negative value exactly halfway between two
 *          integers
 *   9,10   a positive and a negative value whose fraction field has all
 *          52 bits significant
 *   11     2^-53, half a unit in the last place of one, so that one
 *          plus it is an exact tie between two doubles
 *   12     2^53 + 2, at least 2^53 above one
 *   13     the smallest normal magnitude
 *   14     a denormal
 *   15     the largest finite magnitude
 *   16,17  positive and negative infinity
 *   18     a quiet NaN
 *   19     a signalling NaN [SPU-ISA p:198 s:9.2]
 */
#define CGF_NSD 20
static const unsigned int CGF_SD[CGF_NSD][2] = {
    { 0x00000000u, 0x00000000u },
    { 0x80000000u, 0x00000000u },
    { 0x3ff00000u, 0x00000000u },
    { 0xbff00000u, 0x00000000u },
    { 0x40200000u, 0x00000000u },
    { 0x3fc99999u, 0x9999999au },
    { 0xbfb99999u, 0x9999999au },
    { 0x3ff80000u, 0x00000000u },
    { 0xbff80000u, 0x00000000u },
    { 0x3fffffffu, 0xffffffffu },
    { 0xbfefffffu, 0xffffffffu },
    { 0x3ca00000u, 0x00000000u },
    { 0x43400000u, 0x00000001u },
    { 0x00100000u, 0x00000000u },
    { 0x00000000u, 0x00000001u },
    { 0x7fefffffu, 0xffffffffu },
    { 0x7ff00000u, 0x00000000u },
    { 0xfff00000u, 0x00000000u },
    { 0x7ff80000u, 0x00000000u },
    { 0x7ff40000u, 0x00000000u }
};

#define CGF_PAIR_CASES ((CGF_NSD * CGF_NSD) / 2)

/* The edge pairs: two pairs to a case, one behaviour class to a case,
 * each row { RA high, RA low, RB high, RB low }.
 *
 *   case 0..3  class 16: a result that overflows, that underflows to a
 *              denormal or to zero, or that is an exact tie which round
 *              to nearest even decides
 *   case 4..6  class 17: a NaN operand of each kind, and the invalid
 *              pairs infinity minus infinity and zero times infinity
 *   case 7,8   class 18: a zero result from operands of opposite sign
 */
#define CGF_ED_CASES 9
static const unsigned int CGF_ED[CGF_ED_CASES * 2][4] = {
    /* class 16: overflow */
    { 0x7fefffffu, 0xffffffffu, 0x7fefffffu, 0xffffffffu },  /* Dmax + Dmax */
    { 0x7fe00000u, 0x00000000u, 0x7fe00000u, 0x00000000u },  /* 2^1023 squared */
    /* class 16: underflow to a denormal and to zero */
    { 0x00100000u, 0x00000000u, 0x3fe00000u, 0x00000000u },  /* Nmin * 0.5 */
    { 0x00000000u, 0x00000003u, 0x3fd00000u, 0x00000000u },  /* 3 ulp * 0.25 */
    /* class 16: exact ties */
    { 0x3ff00000u, 0x00000000u, 0x3ca00000u, 0x00000000u },  /* 1 + 2^-53 */
    { 0x40000000u, 0x00000001u, 0x3cb00000u, 0x00000000u },  /* (2+2^-51) + 2^-52 */
    /* class 16: exact ties with an odd last bit */
    { 0x3ff00000u, 0x00000003u, 0x3ca00000u, 0x00000000u },
    { 0x43300000u, 0x00000001u, 0x3fe00000u, 0x00000000u },  /* (2^52+1) + 0.5 */
    /* class 17: a NaN of each kind */
    { 0x7ff80000u, 0x00000000u, 0x3ff00000u, 0x00000000u },  /* qNaN and 1 */
    { 0x7ff40000u, 0x00000000u, 0xbff00000u, 0x00000000u },  /* sNaN and -1 */
    /* class 17: infinity with infinity, zero with infinity */
    { 0x7ff00000u, 0x00000000u, 0x7ff00000u, 0x00000000u },
    { 0x80000000u, 0x00000000u, 0xfff00000u, 0x00000000u },
    /* class 17: the two infinities, and two NaNs */
    { 0x7ff00000u, 0x00000000u, 0xfff00000u, 0x00000000u },
    { 0x7ff40000u, 0x00000000u, 0x7ff80000u, 0x00000000u },
    /* class 18: a zero from two equal operands */
    { 0x3ff00000u, 0x00000000u, 0x3ff00000u, 0x00000000u },
    { 0xbff00000u, 0x00000000u, 0xbff00000u, 0x00000000u },
    /* class 18: a zero from the two zeros */
    { 0x00000000u, 0x00000000u, 0x80000000u, 0x00000000u },
    { 0x80000000u, 0x00000000u, 0x00000000u, 0x00000000u }
};
static const unsigned int CGF_ED_CLASS[CGF_ED_CASES] = {
    16, 16, 16, 16, 17, 17, 17, 18, 18
};

/* The ten frds inputs beyond the shared double set: a value that
 * rounds down and one that rounds up to single precision, the exact
 * single-precision ties, values above the largest single magnitude, and
 * values below the smallest single denormal. */
#define CGF_NFX 10
static const unsigned int CGF_FDX[CGF_NFX][2] = {
    { 0x3ff00000u, 0x10000000u },   /* 1 + 2^-24, an exact single tie */
    { 0x3ff00000u, 0x10001000u },   /* a hair above it, rounds up */
    { 0x3ff00000u, 0x0ffff000u },   /* a hair below it, rounds down */
    { 0x3ff00000u, 0x30000000u },   /* 1 + 3 x 2^-24, the other tie */
    { 0x47f00000u, 0x00000000u },   /* 2^128, above the single range */
    { 0x47efffffu, 0xf0000000u },   /* a hair above the largest single */
    { 0x36900000u, 0x00000000u },   /* 2^-150, below the single denormals */
    { 0x36a00000u, 0x00000000u },   /* 2^-149, the smallest single denormal */
    { 0xc7f00000u, 0x00000000u },   /* -2^128 */
    { 0xb6900000u, 0x00000000u }    /* -2^-150 */
};

#define CGF_NFRDS (CGF_NSD + CGF_NFX)
#define CGF_FRDS_CASES (CGF_NFRDS / 2)

#define CGF_CASES (3 * (CGF_PAIR_CASES + CGF_ED_CASES) + CGF_FRDS_CASES)

static void cgf_frds_value(unsigned int n, unsigned int *hi, unsigned int *lo)
{
    if (n < CGF_NSD) {
        *hi = CGF_SD[n][0];
        *lo = CGF_SD[n][1];
    } else {
        *hi = CGF_FDX[n - CGF_NSD][0];
        *lo = CGF_FDX[n - CGF_NSD][1];
    }
}

#ifndef CGF_EXPECT
#define CGF_EXPECT(kern, tag, a, b, c, r) ((void)0)
#endif

/* Run one case: the kernel reads RA in $3 and RB in $4, and the record
 * holds the instruction word, both inputs and the whole result. */
static void cgf_case(unsigned int kern, unsigned int tag, cgq a, cgq b, cgq c)
{
    cgq r = cgf_run(kern, a, b, c);

    CGF_EXPECT(kern, tag, a, b, c, r);
    cgf_pack(cgf_instr(kern), tag, a, b, c, r);
}

static void cgf_run_cases(void)
{
    unsigned int kern, c, s, i, j, jb;
    cgq a, b, zero;

    for (s = 0; s < 4; s++)
        zero.w[s] = 0;

    for (kern = K_DFA; kern <= K_DFM; kern++) {
        /* Class 15: every ordered pair of the shared double set. Pair
         * m is (CGF_SD[i], CGF_SD[j]) with i = m mod 20 and
         * j = (m / 20 + i) mod 20, which runs over all 400 ordered
         * pairs and gives the two slots of a case different values of
         * RA and different values of RB. i and jb = m / 20 run as
         * counters, so no case needs a division. */
        i = 0;
        jb = 0;
        for (c = 0; c < CGF_PAIR_CASES; c++) {
            for (s = 0; s < 2; s++) {
                j = i + jb;
                if (j >= CGF_NSD)
                    j -= CGF_NSD;
                a.w[s * 2] = CGF_SD[i][0];
                a.w[s * 2 + 1] = CGF_SD[i][1];
                b.w[s * 2] = CGF_SD[j][0];
                b.w[s * 2 + 1] = CGF_SD[j][1];
                if (++i == CGF_NSD) {
                    i = 0;
                    if (++jb == CGF_NSD)
                        jb = 0;
                }
            }
            cgf_case(kern, CGF_TAG(kern, 15), a, b, zero);
        }

        /* Classes 16 to 18: the edge pairs. */
        for (c = 0; c < CGF_ED_CASES; c++) {
            for (s = 0; s < 2; s++) {
                a.w[s * 2] = CGF_ED[c * 2 + s][0];
                a.w[s * 2 + 1] = CGF_ED[c * 2 + s][1];
                b.w[s * 2] = CGF_ED[c * 2 + s][2];
                b.w[s * 2 + 1] = CGF_ED[c * 2 + s][3];
            }
            cgf_case(kern, CGF_TAG(kern, CGF_ED_CLASS[c]), a, b, zero);
        }
    }

    /* Class 19: frds. */
    for (c = 0; c < CGF_FRDS_CASES; c++) {
        for (s = 0; s < 2; s++)
            cgf_frds_value(c * 2 + s, &a.w[s * 2], &a.w[s * 2 + 1]);
        cgf_case(K_FRDS, CGF_TAG(K_FRDS, 19), a, zero, zero);
    }
}

#endif /* CGF_TABLE_H */
