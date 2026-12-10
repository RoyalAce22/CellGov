/* The case table of spu_double_fused_add: the double-precision fused
 * forms dfma (RA x RB + RT) and dfnma (the negation of RA x RB + RT).
 *
 * Both forms take the addend from RT, which is also the result register
 * [SPU-ISA p:209] [SPU-ISA p:214], so a case loads RT with its addend
 * first; the record carries that RT input as its third input quadword.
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
 * A double-precision form works on each of the two doubleword slots on
 * its own [SPU-ISA p:198 s:9.2], so one case carries two independent
 * (RA, RB, RT) triples, one per slot; the two doublewords of RA hold
 * different values, as do those of RB, so a result taken from the wrong
 * slot shows. Over the cases of a form both slot positions carry every
 * operand of the set.
 *
 * Case groups, in the order the program runs them:
 *
 *   class 20  every ordered (RA, RB) pair of the double product set,
 *             each with the nine addend classes in RT: 256 pairs x 9
 *             addends = 2304 triples, 1152 cases a form
 *   class 21  triples whose result is a NaN, which the negating form
 *             does not negate [SPU-ISA p:214]: 6 triples, 3 cases a
 *             form
 *
 * 2 * (1152 + 3) = 2310 cases.
 *
 * An addend class is built from the rounded product, so each case first
 * runs dfm on its own operand quadwords and then the form under test.
 * The product itself gets no record; the addend it produced is the RT
 * input the record carries.
 */

#ifndef CGF_TABLE_H
#define CGF_TABLE_H

#include "pack.h"

/* Kernel indices. spu/ops.S lists the kernels in this order, two words
 * each: the instruction, then bi $0. The fused forms read the addend in
 * $3, RA in $4 and RB in $5; the helper dfm reads RA in $3 and RB in
 * $4. */
enum {
    K_DFMA = 0,     /* dfma  $3,$4,$5   RT + RA * RB   [SPU-ISA p:209] */
    K_DFNMA,        /* dfnma $3,$4,$5   -(RT + RA * RB), except that a
                     * QNaN result is not negated      [SPU-ISA p:214] */
    K_DFM,          /* dfm   $3,$3,$4   the rounded product, a helper */
    K_COUNT
};

#define CGF_TAG(kern, cls) (((kern) << 16) | (cls))

/* The independent lanes of a form's result: 2 means the two doubleword
 * slots. */
static unsigned char __attribute__((unused)) cgf_lanes(unsigned int kern)
{
    (void)kern;
    return 2;
}

/* Which input quadwords a form reads: bit 0 RA, bit 1 RB, bit 2 the RT
 * input. */
static unsigned char __attribute__((unused)) cgf_inputs(unsigned int kern)
{
    return kern == K_DFM ? (1 | 2) : (1 | 2 | 4);
}

/* Which input quadwords must hold a different operand in every lane.
 * RA and RB do; RT holds the addend classes, and a class such as a zero
 * or a one is one value in both lanes by its nature. */
static unsigned char __attribute__((unused)) cgf_distinct(unsigned int kern)
{
    (void)kern;
    return 1 | 2;
}

/* The double-precision product set, 16 doubleword values of the shared
 * double set, each as its high and low word.
 *
 *   0,1    positive and negative zero
 *   2,3,4  one, minus one and a power of two above one
 *   5      a value below one in magnitude
 *   6      a value exactly halfway between two integers
 *   7,8    a positive and a negative value whose fraction field has all
 *          52 bits significant
 *   9      2^-53, half a unit in the last place of one
 *   10     2^53 + 2, at least 2^53 above one
 *   11     the smallest normal magnitude
 *   12     the largest finite magnitude
 *   13     positive infinity
 *   14     a quiet NaN
 *   15     a signalling NaN [SPU-ISA p:198 s:9.2]
 */
#define CGF_NPS 16
static const unsigned int CGF_PS[CGF_NPS][2] = {
    { 0x00000000u, 0x00000000u },
    { 0x80000000u, 0x00000000u },
    { 0x3ff00000u, 0x00000000u },
    { 0xbff00000u, 0x00000000u },
    { 0x40200000u, 0x00000000u },
    { 0x3fc99999u, 0x9999999au },
    { 0x3ff80000u, 0x00000000u },
    { 0x3fffffffu, 0xffffffffu },
    { 0xbfefffffu, 0xffffffffu },
    { 0x3ca00000u, 0x00000000u },
    { 0x43400000u, 0x00000001u },
    { 0x00100000u, 0x00000000u },
    { 0x7fefffffu, 0xffffffffu },
    { 0x7ff00000u, 0x00000000u },
    { 0x7ff80000u, 0x00000000u },
    { 0x7ff40000u, 0x00000000u }
};

#define CGF_PAIRS (CGF_NPS * CGF_NPS)
#define CGF_ADDENDS 9
/* 2304 triples a form, two to a case. */
#define CGF_GRID_CASES ((CGF_PAIRS * CGF_ADDENDS) / 2)

/* How many times each ordered (RA, RB) pair of the product set occurs
 * in the cases of one form and class, or 0 when the group is not a
 * full ordered-pair grid. Class 20 is the grid, once for each addend
 * class; the triples of class 21 are not. */
static unsigned int __attribute__((unused)) cgf_grid_mult(unsigned int form,
                                                          unsigned int cls)
{
    (void)form;
    return cls == 20 ? CGF_ADDENDS : 0;
}

/* The addend classes, from the rounded product (phi, plo) of the case's
 * slot:
 *
 *   0  positive zero
 *   1  negative zero
 *   2  one
 *   3  the exact negation of the rounded product, so the result
 *      cancels to zero and the sign of that zero shows
 *   4  one unit in the last place away from that negation, so the
 *      exact, unrounded product decides the result
 *   5  100 binades below the product in magnitude, or a zero of the
 *      product's sign when the product is that small already
 *   6  100 binades above it, or the largest finite magnitude when the
 *      product is that large already
 *   7  infinity of the sign opposite to the product
 *   8  a quiet NaN
 */
static void cgf_addend(unsigned int cls, unsigned int phi, unsigned int plo,
                       unsigned int *hi, unsigned int *lo)
{
    unsigned int sign = phi & 0x80000000u;
    unsigned int mag = phi & 0x7fffffffu;
    unsigned int step = 100u << 20;

    switch (cls) {
    case 0:
        *hi = 0x00000000u;
        *lo = 0x00000000u;
        break;
    case 1:
        *hi = 0x80000000u;
        *lo = 0x00000000u;
        break;
    case 2:
        *hi = 0x3ff00000u;
        *lo = 0x00000000u;
        break;
    case 3:
        *hi = phi ^ 0x80000000u;
        *lo = plo;
        break;
    case 4:
        *hi = phi ^ 0x80000000u;
        *lo = plo ^ 1u;
        break;
    case 5:
        if (mag >= step) {
            *hi = sign | (mag - step);
            *lo = plo;
        } else {
            *hi = sign;
            *lo = 0x00000000u;
        }
        break;
    case 6:
        if (mag <= 0x7fefffffu - step) {
            *hi = sign | (mag + step);
            *lo = plo;
        } else {
            *hi = sign | 0x7fefffffu;
            *lo = 0xffffffffu;
        }
        break;
    case 7:
        *hi = (sign ^ 0x80000000u) | 0x7ff00000u;
        *lo = 0x00000000u;
        break;
    default:
        *hi = 0x7ff80000u;
        *lo = 0x00000000u;
        break;
    }
}

/* Class 21: six triples whose result is a NaN, two to a case, each row
 * { RA high, RA low, RB high, RB low, RT high, RT low }. */
#define CGF_NN_CASES 3
static const unsigned int CGF_NN[CGF_NN_CASES * 2][6] = {
    { 0x7ff80000u, 0x00000000u, 0x3ff00000u, 0x00000000u,
      0x00000000u, 0x00000000u },                       /* qNaN * 1 + 0 */
    { 0x7ff00000u, 0x00000000u, 0x00000000u, 0x00000000u,
      0x3ff00000u, 0x00000000u },                       /* inf * 0 + 1 */
    { 0x7ff40000u, 0x00000000u, 0xbff00000u, 0x00000000u,
      0x00000000u, 0x00000000u },                       /* sNaN * -1 + 0 */
    { 0x3ff00000u, 0x00000000u, 0x3ff00000u, 0x00000000u,
      0x7ff80000u, 0x00000000u },                       /* 1 * 1 + qNaN */
    { 0x7ff00000u, 0x00000000u, 0x3ff00000u, 0x00000000u,
      0xfff00000u, 0x00000000u },                       /* inf * 1 + -inf */
    { 0x00000000u, 0x00000000u, 0x7ff00000u, 0x00000000u,
      0x7ff40000u, 0x00000000u }                        /* 0 * inf + sNaN */
};

#define CGF_CASES (2 * (CGF_GRID_CASES + CGF_NN_CASES))

#ifndef CGF_EXPECT
#define CGF_EXPECT(kern, tag, a, b, c, r) ((void)0)
#endif

/* Run one case. The fused form reads its addend in $3, which is the RT
 * the instruction both reads and writes, RA in $4 and RB in $5. The
 * record holds the instruction word, RA, RB, the RT input and the whole
 * result. */
static void cgf_case(unsigned int kern, unsigned int tag, cgq a, cgq b, cgq c)
{
    cgq r = cgf_run(kern, c, a, b);

    CGF_EXPECT(kern, tag, a, b, c, r);
    cgf_pack(cgf_instr(kern), tag, a, b, c, r);
}

static void cgf_run_cases(void)
{
    unsigned int kern, c, s, p, t, i, j, k;
    unsigned int kc[2];
    cgq a, b, rt, prod, zero;

    for (s = 0; s < 4; s++)
        zero.w[s] = 0;

    for (kern = K_DFMA; kern <= K_DFNMA; kern++) {
        /* Class 20: every ordered (RA, RB) pair with every addend
         * class. Triple m = 256t + p takes the pair p and the addend
         * class (p + 2t) mod 9, so each pair meets all nine classes and
         * two neighbouring triples differ in RA, in RB and in the
         * addend. The triples run in the order of m, two to a case; the
         * addend class runs as a counter and the digits of p are its
         * low and high nibble, so no case needs a division. */
        p = 0;
        t = 0;
        k = 0;
        for (c = 0; c < CGF_GRID_CASES; c++) {
            for (s = 0; s < 2; s++) {
                i = p % CGF_NPS;
                j = (p / CGF_NPS + i) % CGF_NPS;
                a.w[s * 2] = CGF_PS[i][0];
                a.w[s * 2 + 1] = CGF_PS[i][1];
                b.w[s * 2] = CGF_PS[j][0];
                b.w[s * 2 + 1] = CGF_PS[j][1];
                kc[s] = k;
                if (++k == CGF_ADDENDS)
                    k = 0;
                if (++p == CGF_PAIRS) {
                    p = 0;
                    t++;
                    k = (2 * t) % CGF_ADDENDS;
                }
            }
            prod = cgf_helper(K_DFM, a, b, zero);
            for (s = 0; s < 2; s++)
                cgf_addend(kc[s], prod.w[s * 2], prod.w[s * 2 + 1],
                           &rt.w[s * 2], &rt.w[s * 2 + 1]);
            cgf_case(kern, CGF_TAG(kern, 20), a, b, rt);
        }

        /* Class 21: the NaN results. */
        for (c = 0; c < CGF_NN_CASES; c++) {
            for (s = 0; s < 2; s++) {
                a.w[s * 2] = CGF_NN[c * 2 + s][0];
                a.w[s * 2 + 1] = CGF_NN[c * 2 + s][1];
                b.w[s * 2] = CGF_NN[c * 2 + s][2];
                b.w[s * 2 + 1] = CGF_NN[c * 2 + s][3];
                rt.w[s * 2] = CGF_NN[c * 2 + s][4];
                rt.w[s * 2 + 1] = CGF_NN[c * 2 + s][5];
            }
            cgf_case(kern, CGF_TAG(kern, 21), a, b, rt);
        }
    }
}

#endif /* CGF_TABLE_H */
