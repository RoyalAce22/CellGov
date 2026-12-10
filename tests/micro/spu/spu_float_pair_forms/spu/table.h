/* The case table of spu_float_pair_forms: the single-precision pair
 * forms fa, fs and fm and the compares fceq, fcmeq, fcgt and fcmgt.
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
 * A single-precision form works on each of the four word slots on its
 * own [SPU-ISA p:196 s:9.1], so one case carries four independent
 * operand pairs, one per slot, and the four slots of RA hold four
 * different values, as do the four slots of RB: a result taken from
 * the wrong slot shows. Over the cases of a form every slot position
 * carries every operand of the set.
 *
 * Case groups, in the order the program runs them:
 *
 *   class 1,7  every ordered pair of the shared single set, for each
 *              of the seven forms: 400 pairs, 100 cases a form
 *   class 2-6  the edge pairs below, for fa, fs and fm: 32 pairs,
 *              8 cases a form
 *
 * 7 * 100 + 3 * 8 = 724 cases.
 */

#ifndef CGF_TABLE_H
#define CGF_TABLE_H

#include "pack.h"

/* Kernel indices. spu/ops.S lists the kernels in this order, two words
 * each: the instruction under test on ($3, $4), then bi $0. */
enum {
    K_FA = 0,       /* fa    $3,$3,$4   RA + RB          [SPU-ISA p:202] */
    K_FS,           /* fs    $3,$3,$4   RA - RB          [SPU-ISA p:204] */
    K_FM,           /* fm    $3,$3,$4   RA * RB          [SPU-ISA p:206] */
    K_FCEQ,         /* fceq  $3,$3,$4                    [SPU-ISA p:231] */
    K_FCMEQ,        /* fcmeq $3,$3,$4                    [SPU-ISA p:232] */
    K_FCGT,         /* fcgt  $3,$3,$4                    [SPU-ISA p:233] */
    K_FCMGT,        /* fcmgt $3,$3,$4                    [SPU-ISA p:234] */
    K_COUNT
};

#define CGF_TAG(kern, cls) (((kern) << 16) | (cls))

/* The independent lanes of a form's result: 1 means the four word
 * slots, 2 the two doubleword slots, 3 the left word of each doubleword
 * slot. Every form here works on the four word slots. */
static unsigned char __attribute__((unused)) cgf_lanes(unsigned int kern)
{
    (void)kern;
    return 1;
}

/* Which input quadwords a form reads: bit 0 RA, bit 1 RB, bit 2 RC or
 * the RT input. Every form here reads RA and RB. */
static unsigned char __attribute__((unused)) cgf_inputs(unsigned int kern)
{
    (void)kern;
    return 1 | 2;
}

/* How many times each ordered pair of the operand set occurs in the
 * cases of one form and class, or 0 when the group is not a full
 * ordered-pair grid. Classes 1 and 7 are the grid; the edge pairs of
 * classes 2 to 6 are not. */
static unsigned int __attribute__((unused)) cgf_grid_mult(unsigned int form,
                                                          unsigned int cls)
{
    (void)form;
    return (cls == 1 || cls == 7) ? 1 : 0;
}

/* Which input quadwords must hold a different operand in every lane:
 * both of them, in every form here. */
static unsigned char __attribute__((unused)) cgf_distinct(unsigned int kern)
{
    (void)kern;
    return 1 | 2;
}

/* The shared single-precision operand set, 20 word values.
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

/* 400 ordered pairs, four to a case. */
#define CGF_GRID_CASES ((CGF_NSS * CGF_NSS) / 4)

/* The edge pairs: four pairs to a case, one behaviour class to a case.
 * CGF_EP_CLASS gives the class of each case.
 *
 *   case 0,1  class 2: an exact result above the largest extended-range
 *             magnitude, which saturates [SPU-ISA p:196 s:9.1]
 *   case 2    class 3: an exact result below the smallest normal
 *             magnitude, which gives zero
 *   case 3,4  class 4: an exact result that is not representable, which
 *             truncates
 *   case 5    class 6: a zero result from operands of opposite sign
 *   case 6    class 5: an exponent-255 or denormal operand
 *   case 7    class 6: a zero result from operands of equal sign
 */
#define CGF_EP_CASES 8
static const unsigned int CGF_EP[CGF_EP_CASES * 4][2] = {
    /* class 2: fa and fm leave the top of the range */
    { 0x7f7fffffu, 0x7f7fffffu },   /* Fmax + Fmax, Fmax * Fmax */
    { 0x7f000000u, 0x40000000u },   /* 2^127 * 2 */
    { 0x7fffffffu, 0x3f800000u },   /* Smax + 1 */
    { 0xff000000u, 0xc0000000u },   /* -2^127 * -2 */
    /* class 2 again, with negative results and larger products */
    { 0xff7fffffu, 0xff7fffffu },   /* -Fmax + -Fmax */
    { 0x7f7fffffu, 0x4b800001u },   /* Fmax * (2^24 + 2) */
    { 0x5f800000u, 0x5f800000u },   /* 2^64 * 2^64 */
    { 0xdf800000u, 0x5f800001u },   /* -2^64 * ~2^64 */
    /* class 3: the result falls below the smallest normal magnitude */
    { 0x00800000u, 0x00800001u },   /* Nmin - ~Nmin */
    { 0x1f800000u, 0x1f000000u },   /* 2^-65 * 2^-66 */
    { 0x00800001u, 0x3f000000u },   /* ~Nmin * 0.5 */
    { 0x20000000u, 0x1f800001u },   /* 2^-63 * ~2^-65 */
    /* class 4: the exact result needs more than 24 bits */
    { 0x3f800000u, 0x33800000u },   /* 1 + 2^-24 */
    { 0x3fffffffu, 0x33000000u },   /* (2 - 2^-23) + 2^-25 */
    { 0x3f800001u, 0x3f800002u },   /* a product of two 24-bit values */
    { 0x4b800001u, 0x3f800003u },
    /* class 4 again */
    { 0x3fffffffu, 0x3ffffffeu },
    { 0x40490fdbu, 0x3eaaaaabu },   /* pi * 1/3 */
    { 0x4b7fffffu, 0x3f800001u },
    { 0xbfffffffu, 0x3fbfffffu },   /* a negative product */
    /* class 6: a zero result from operands of opposite sign */
    { 0x3f800000u, 0x3f800000u },   /* fs: 1 - 1 */
    { 0xbf800000u, 0xbf800000u },   /* fs: -1 - -1 */
    { 0x00000000u, 0x80000000u },   /* fa: +0 + -0 */
    { 0x80000000u, 0x00000000u },   /* fs: -0 - +0 */
    /* class 5: exponent-255 and denormal operands */
    { 0x7f800000u, 0xff800000u },   /* the two infinity patterns */
    { 0x7fc00000u, 0x00000001u },   /* a NaN pattern and a denormal */
    { 0x00000001u, 0x80000001u },   /* two denormals */
    { 0xffffffffu, 0x7fffffffu },   /* -Smax and Smax */
    /* class 6: a zero result from operands of equal sign */
    { 0x80000000u, 0x80000000u },   /* fa: -0 + -0 */
    { 0x00000000u, 0x00000000u },   /* fa: +0 + +0 */
    { 0x80000001u, 0x80000001u },   /* two negative denormals */
    { 0x00000001u, 0x00000001u }
};
static const unsigned int CGF_EP_CLASS[CGF_EP_CASES] = { 2, 2, 3, 4, 4, 6, 5, 6 };

#define CGF_CASES (K_COUNT * CGF_GRID_CASES + 3 * CGF_EP_CASES)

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

    /* Classes 1 and 7: every ordered pair of the shared single set.
     * Pair m is (CGF_SS[i], CGF_SS[j]) with i = m mod 20 and
     * j = (m / 20 + i) mod 20, which runs over all 400 ordered pairs
     * and gives the four slots of a case four different values of RA
     * and four different values of RB. i and jb = m / 20 run as
     * counters, so no case needs a division. */
    for (kern = 0; kern < K_COUNT; kern++) {
        i = 0;
        jb = 0;
        for (c = 0; c < CGF_GRID_CASES; c++) {
            for (s = 0; s < 4; s++) {
                j = i + jb;
                if (j >= CGF_NSS)
                    j -= CGF_NSS;
                a.w[s] = CGF_SS[i];
                b.w[s] = CGF_SS[j];
                if (++i == CGF_NSS) {
                    i = 0;
                    if (++jb == CGF_NSS)
                        jb = 0;
                }
            }
            cgf_case(kern, CGF_TAG(kern, kern <= K_FM ? 1u : 7u), a, b, zero);
        }
    }

    /* Classes 2 to 6: the edge pairs, on the three arithmetic forms. */
    for (kern = K_FA; kern <= K_FM; kern++)
        for (c = 0; c < CGF_EP_CASES; c++) {
            for (s = 0; s < 4; s++) {
                a.w[s] = CGF_EP[c * 4 + s][0];
                b.w[s] = CGF_EP[c * 4 + s][1];
            }
            cgf_case(kern, CGF_TAG(kern, CGF_EP_CLASS[c]), a, b, zero);
        }
}

#endif /* CGF_TABLE_H */
