/* The case table of spu_float_fused_forms: the single-precision fused
 * forms fma (RA x RB + RC), fnms (RC - RA x RB) and fms (RA x RB - RC).
 *
 * Portable C, included by the SPU program and by the host packing
 * check. The includer provides, before including this file:
 *
 *   unsigned int cgf_instr(unsigned int kern)   the 32-bit instruction
 *                                               word of a kernel
 *   cgq cgf_run(unsigned int kern, cgq, cgq, cgq)
 *                                               run the kernel on
 *                                               ($3, $4, $5)
 *   cgq cgf_helper(unsigned int kern, cgq, cgq, cgq)
 *                                               the same, for an
 *                                               instruction that is not
 *                                               the one under test
 *   CGF_EXPECT(kern, tag, a, b, c, r)           optional hook, empty
 *                                               in the SPU program
 *
 * A single-precision form works on each of the four word slots on its
 * own [SPU-ISA p:196 s:9.1], so one case carries four independent
 * (RA, RB, RC) triples, one per slot; the four slots of RA hold four
 * different values, as do the four slots of RB, so a result taken from
 * the wrong slot shows. Over the cases of a form every slot position
 * carries every operand of the set.
 *
 * Case groups, in the order the program runs them:
 *
 *   class 8  every ordered (RA, RB) pair of the shared single set, each
 *            with the eight addend classes in RC: 400 pairs x 8
 *            addends = 3200 triples, 800 cases a form
 *   class 9  products that leave the extended range before the add,
 *            which the fused forms do not limit [SPU-ISA p:208], and
 *            sums that saturate after it: 8 triples, 2 cases a form
 *
 * 3 * (800 + 2) = 2406 cases.
 *
 * An addend class is built from the rounded product, so each case first
 * runs fm on its own operand quadwords and then the form under test.
 * The product itself gets no record; the addend it produced is the RC
 * the record carries.
 */

#ifndef CGF_TABLE_H
#define CGF_TABLE_H

#include "pack.h"

/* Kernel indices. spu/ops.S lists the kernels in this order, two words
 * each: the instruction on ($3, $4, $5), then bi $0. */
enum {
    K_FMA = 0,      /* fma  $3,$3,$4,$5   RA * RB + RC  [SPU-ISA p:208] */
    K_FNMS,         /* fnms $3,$3,$4,$5   RC - RA * RB  [SPU-ISA p:210] */
    K_FMS,          /* fms  $3,$3,$4,$5   RA * RB - RC  [SPU-ISA p:212] */
    K_FM,           /* fm   $3,$3,$4      the rounded product, a helper */
    K_COUNT
};

#define CGF_TAG(kern, cls) (((kern) << 16) | (cls))

/* The independent lanes of a form's result: 1 means the four word
 * slots. Every form here works on the four word slots. */
static unsigned char __attribute__((unused)) cgf_lanes(unsigned int kern)
{
    (void)kern;
    return 1;
}

/* Which input quadwords a form reads: bit 0 RA, bit 1 RB, bit 2 RC. */
static unsigned char __attribute__((unused)) cgf_inputs(unsigned int kern)
{
    return kern == K_FM ? (1 | 2) : (1 | 2 | 4);
}

/* Which input quadwords must hold a different operand in every lane.
 * RA and RB do; RC holds the addend classes, and a class such as a
 * zero or a one is one value in every lane by its nature. */
static unsigned char __attribute__((unused)) cgf_distinct(unsigned int kern)
{
    (void)kern;
    return 1 | 2;
}

/* The shared single-precision operand set, 20 word values; the same set
 * the other single-precision tests of this family use.
 *
 *   0,1    positive and negative zero
 *   2,3,4  one, minus one and a power of two above one
 *   5,6    a positive and a negative value below one in magnitude
 *   7,8    a positive and a negative value exactly halfway between two
 *          integers
 *   9,10   a positive and a negative value whose fraction field has all
 *          23 bits significant, so a truncated result differs from a
 *          rounded one
 *   11     2^24 + 2, at least 2^24 above 1.0 and above entry 5, so in a
 *          sum the smaller operand is lost or cut
 *   12     the smallest normal magnitude (exponent field 1, fraction 0)
 *   13     a denormal (exponent field 0, fraction nonzero), which the
 *          extended-range mode reads as zero [SPU-ISA p:196 s:9.1]
 *   14     the largest IEEE finite magnitude (exponent field 254,
 *          fraction all ones)
 *   15,16  the patterns IEEE reads as positive and negative infinity
 *   17     the pattern IEEE reads as a NaN
 *   18,19  the largest extended-range magnitude, positive and negative
 *          (exponent field 255, fraction all ones)
 */
#define CGF_NSS 20
static const unsigned int CGF_SS[CGF_NSS] = {
    0x00000000u, 0x80000000u,
    0x3f800000u, 0xbf800000u, 0x41000000u,
    0x3e200000u, 0xbdcccccdu,
    0x3fc00000u, 0xbfc00000u,
    0x3fffffffu, 0xbf7fffffu,
    0x4b800001u,
    0x00800000u,
    0x00000001u,
    0x7f7fffffu,
    0x7f800000u, 0xff800000u,
    0x7fc00000u,
    0x7fffffffu, 0xffffffffu
};

#define CGF_PAIRS (CGF_NSS * CGF_NSS)
#define CGF_ADDENDS 8
/* 3200 triples a form, four to a case. */
#define CGF_GRID_CASES ((CGF_PAIRS * CGF_ADDENDS) / 4)

/* How many times each ordered (RA, RB) pair of the operand set occurs
 * in the cases of one form and class, or 0 when the group is not a full
 * ordered-pair grid. Class 8 is the grid, once for each addend class;
 * the triples of class 9 are not. */
static unsigned int __attribute__((unused)) cgf_grid_mult(unsigned int form,
                                                          unsigned int cls)
{
    (void)form;
    return cls == 8 ? CGF_ADDENDS : 0;
}

/* The addend classes, from the rounded product p of the case's slot:
 *
 *   0  positive zero
 *   1  negative zero
 *   2  one
 *   3  the exact negation of the rounded product, so the result
 *      cancels to zero and the sign of that zero shows
 *   4  one unit in the last place away from that negation, so the
 *      exact, unrounded product decides the result
 *   5  60 binades below the product in magnitude, or a zero of the
 *      product's sign when the product is that small already
 *   6  60 binades above it, or the largest extended-range magnitude
 *      when the product is that large already
 *   7  the largest extended-range magnitude
 */
static unsigned int cgf_addend(unsigned int cls, unsigned int p)
{
    unsigned int sign = p & 0x80000000u;
    unsigned int mag = p & 0x7fffffffu;
    unsigned int step = 60u << 23;

    switch (cls) {
    case 0:
        return 0x00000000u;
    case 1:
        return 0x80000000u;
    case 2:
        return 0x3f800000u;
    case 3:
        return p ^ 0x80000000u;
    case 4:
        return (p ^ 0x80000000u) ^ 1u;
    case 5:
        return mag >= step ? (sign | (mag - step)) : sign;
    case 6:
        return mag <= 0x7fffffffu - step ? (sign | (mag + step))
                                         : (sign | 0x7fffffffu);
    default:
        return 0x7fffffffu;
    }
}

/* Class 9: four triples whose product leaves the extended range before
 * the add, then four whose product stays in range and whose sum
 * saturates. (RA, RB, RC) a row, four rows to a case. */
#define CGF_FP_CASES 2
static const unsigned int CGF_FP[CGF_FP_CASES * 4][3] = {
    { 0x7f7fffffu, 0x7f7fffffu, 0x00000000u },  /* Fmax * Fmax + 0 */
    { 0x5f800000u, 0x5f800001u, 0x3f800000u },  /* 2^64 * ~2^64 + 1 */
    { 0x7f000000u, 0x40000000u, 0xff000000u },  /* 2^128 - 2^127 */
    { 0xdf800000u, 0x5f800002u, 0x7fffffffu },  /* -2^128 + Smax */
    { 0x7f000000u, 0x3f800000u, 0x7f000000u },  /* 2^127 + 2^127 */
    { 0x7f7fffffu, 0x3f800001u, 0x7f7fffffu },
    { 0xff000000u, 0x3f800002u, 0xff000000u },  /* a negative saturation */
    { 0x7effffffu, 0x40000000u, 0x7f7ffffeu }
};

#define CGF_CASES (3 * (CGF_GRID_CASES + CGF_FP_CASES))

#ifndef CGF_EXPECT
#define CGF_EXPECT(kern, tag, a, b, c, r) ((void)0)
#endif

/* Run one case: the kernel reads RA in $3, RB in $4 and RC in $5, and
 * the record holds the instruction word, all three inputs and the whole
 * result. */
static void cgf_case(unsigned int kern, unsigned int tag, cgq a, cgq b, cgq c)
{
    cgq r = cgf_run(kern, a, b, c);

    CGF_EXPECT(kern, tag, a, b, c, r);
    cgf_pack(cgf_instr(kern), tag, a, b, c, r);
}

static void cgf_run_cases(void)
{
    unsigned int kern, c, s, p, t, i, j, jb, kb;
    unsigned int kc[4];
    cgq a, b, rc, prod, zero;

    for (s = 0; s < 4; s++)
        zero.w[s] = 0;

    for (kern = K_FMA; kern <= K_FMS; kern++) {
        /* Class 8: every ordered (RA, RB) pair with every addend class.
         * Triple m = 400t + p takes the pair p and the addend class
         * (p + 5t) mod 8, so each pair meets all eight classes and four
         * neighbouring triples differ in RA, in RB and in the addend.
         * The triples run in the order of m, four to a case; p, its
         * digits i = p mod 20 and jb = p / 20, and the addend class run
         * as counters, so no case needs a division. */
        p = 0;
        t = 0;
        kb = 0;
        i = 0;
        jb = 0;
        for (c = 0; c < CGF_GRID_CASES; c++) {
            for (s = 0; s < 4; s++) {
                j = i + jb;
                if (j >= CGF_NSS)
                    j -= CGF_NSS;
                a.w[s] = CGF_SS[i];
                b.w[s] = CGF_SS[j];
                kc[s] = (p + kb) & (CGF_ADDENDS - 1);
                p++;
                if (++i == CGF_NSS) {
                    i = 0;
                    jb++;
                }
                if (p == CGF_PAIRS) {
                    p = 0;
                    t++;
                    kb = (5 * t) & (CGF_ADDENDS - 1);
                    i = 0;
                    jb = 0;
                }
            }
            prod = cgf_helper(K_FM, a, b, zero);
            for (s = 0; s < 4; s++)
                rc.w[s] = cgf_addend(kc[s], prod.w[s]);
            cgf_case(kern, CGF_TAG(kern, 8), a, b, rc);
        }

        /* Class 9: the products that leave the range and the sums that
         * saturate. */
        for (c = 0; c < CGF_FP_CASES; c++) {
            for (s = 0; s < 4; s++) {
                a.w[s] = CGF_FP[c * 4 + s][0];
                b.w[s] = CGF_FP[c * 4 + s][1];
                rc.w[s] = CGF_FP[c * 4 + s][2];
            }
            cgf_case(kern, CGF_TAG(kern, 9), a, b, rc);
        }
    }
}

#endif /* CGF_TABLE_H */
