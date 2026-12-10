/* The case table of spu_float_estimate_forms: the single-precision
 * estimates frest and frsqest, the interpolate fi, and fesd, the
 * conversion of the left word of each doubleword slot to double
 * precision.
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
 * frest, frsqest and fi work on each of the four word slots on their
 * own [SPU-ISA p:196 s:9.1], so a case of theirs carries four
 * independent inputs, one per slot, and the four slots of RA hold four
 * different values. fesd reads the left word of each of the two
 * doubleword slots [SPU-ISA p:225], so a case of it carries two inputs,
 * in the left words, and the two left words differ.
 *
 * Case groups, in the order the program runs them:
 *
 *   class 10  the input sweep, on frest and on frsqest: for each of the
 *             32 values of the top five fraction bits, two patterns of
 *             the lower 18 fraction bits, at six exponent fields (0, 1,
 *             an even and an odd one in the middle, 254 and 255, since
 *             frsqest reads the exponent's parity), at both signs:
 *             768 inputs, 192 cases a form
 *   class 11  every value of the shared single set, on frest and on
 *             frsqest: 20 inputs, 5 cases a form
 *   class 12  fi with each sweep input in RA and its frest result in
 *             RB, and again with its frsqest result in RB: 2 x 768
 *             inputs, 2 x 192 cases
 *   class 13  fi on every ordered pair of the shared single set, so RB
 *             also holds values that are not an estimate: 400 pairs,
 *             100 cases
 *   class 14  fesd on every value of the shared single set in the left
 *             word, with the right word of each doubleword slot
 *             nonzero, which the form ignores: 20 inputs, 10 cases
 *
 * 2 * 192 + 2 * 5 + 2 * 192 + 100 + 10 = 888 cases.
 *
 * A case of fi whose RB is an estimate runs the estimate on its own
 * first; the estimate gets no record, and the case records it as fi's
 * RB input.
 */

#ifndef CGF_TABLE_H
#define CGF_TABLE_H

#include "pack.h"

/* Kernel indices. spu/ops.S lists the kernels in this order, two words
 * each: the instruction on ($3, $4), then bi $0. */
enum {
    K_FREST = 0,    /* frest   $3,$3                     [SPU-ISA p:215] */
    K_FRSQEST,      /* frsqest $3,$3                     [SPU-ISA p:217] */
    K_FI,           /* fi      $3,$3,$4                  [SPU-ISA p:219] */
    K_FESD,         /* fesd    $3,$3                     [SPU-ISA p:225] */
    K_COUNT
};

#define CGF_TAG(kern, cls) (((kern) << 16) | (cls))

/* The independent lanes of a form's result: 1 means the four word
 * slots, 3 the left word of each doubleword slot. */
static unsigned char __attribute__((unused)) cgf_lanes(unsigned int kern)
{
    return kern == K_FESD ? 3 : 1;
}

/* Which input quadwords a form reads: bit 0 RA, bit 1 RB. */
static unsigned char __attribute__((unused)) cgf_inputs(unsigned int kern)
{
    return kern == K_FI ? (1 | 2) : 1;
}

/* How many times each ordered pair of the shared single set occurs in
 * the cases of one form and class, or 0 when the group is not a full
 * ordered-pair grid. Class 13, fi over the pairs of the set, is the
 * grid; the sweep groups and the fesd group are not. */
static unsigned int __attribute__((unused)) cgf_grid_mult(unsigned int form,
                                                          unsigned int cls)
{
    (void)form;
    return cls == 13 ? 1 : 0;
}

/* Which input quadwords must hold a different operand in every lane.
 * RB of fi is an estimate, and two neighbouring inputs can share one,
 * so only RA carries the requirement. */
static unsigned char __attribute__((unused)) cgf_distinct(unsigned int kern)
{
    (void)kern;
    return 1;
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
 *          23 bits significant
 *   11     2^24 + 2, at least 2^24 above 1.0 and above entry 5
 *   12     the smallest normal magnitude (exponent field 1, fraction 0)
 *   13     a denormal (exponent field 0, fraction nonzero), which the
 *          extended-range mode reads as zero [SPU-ISA p:196 s:9.1]
 *   14     the largest IEEE finite magnitude
 *   15,16  the patterns IEEE reads as positive and negative infinity
 *   17     the pattern IEEE reads as a NaN
 *   18,19  the largest extended-range magnitude, positive and negative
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

/* The sweep of class 10, 768 inputs: sign, exponent field, the top five
 * fraction bits and a pattern of the lower 18. Four neighbouring
 * inputs differ, so the four slots of a case hold four different
 * operands. */
#define CGF_SWEEP 768
#define CGF_SWEEP_CASES (CGF_SWEEP / 4)

static unsigned int cgf_sweep(unsigned int n)
{
    static const unsigned int low[2] = { 0x00000u, 0x3ffffu };
    static const unsigned int ex[6] = { 0u, 1u, 100u, 127u, 254u, 255u };
    /* Input n of 768 is the sign in n / 384, the exponent field in
     * (n / 64) mod 6, the top five fraction bits in (n / 2) mod 32 and
     * the lower pattern in n mod 2. Since 384 = 6 x 64, the digits come
     * out of a compare and two shifts, with no division. */
    unsigned int s = n >= 384 ? 1u : 0u;
    unsigned int r = n - 384u * s;
    unsigned int e = r >> 6;
    unsigned int f5 = (r >> 1) & 31u;
    unsigned int l = n & 1u;

    return (s << 31) | (ex[e] << 23) | (f5 << 18) | low[l];
}

/* The right word of each doubleword slot in a case of fesd: nonzero,
 * and different from one case to the next. */
static unsigned int cgf_filler(unsigned int n)
{
    return 0xa5a50001u + n * 0x00010100u;
}

#define CGF_SS_CASES (CGF_NSS / 4)
#define CGF_PAIR_CASES ((CGF_NSS * CGF_NSS) / 4)
#define CGF_FESD_CASES (CGF_NSS / 2)

#define CGF_CASES (2 * CGF_SWEEP_CASES + 2 * CGF_SS_CASES \
                   + 2 * CGF_SWEEP_CASES + CGF_PAIR_CASES + CGF_FESD_CASES)

#ifndef CGF_EXPECT
#define CGF_EXPECT(kern, tag, a, b, c, r) ((void)0)
#endif

/* Run one case: the kernel reads RA in $3 and, for fi, RB in $4, and
 * the record holds the instruction word, the inputs and the whole
 * result. */
static void cgf_case(unsigned int kern, unsigned int tag, cgq a, cgq b, cgq c)
{
    cgq r = cgf_run(kern, a, b, c);

    CGF_EXPECT(kern, tag, a, b, c, r);
    cgf_pack(cgf_instr(kern), tag, a, b, c, r);
}

static void cgf_run_cases(void)
{
    unsigned int kern, c, s, i, j, jb;
    cgq a, b, est, zero;

    for (s = 0; s < 4; s++)
        zero.w[s] = 0;

    /* Class 10: the sweep, on both estimates. */
    for (kern = K_FREST; kern <= K_FRSQEST; kern++)
        for (c = 0; c < CGF_SWEEP_CASES; c++) {
            for (s = 0; s < 4; s++)
                a.w[s] = cgf_sweep(c * 4 + s);
            cgf_case(kern, CGF_TAG(kern, 10), a, zero, zero);
        }

    /* Class 11: the shared single set, on both estimates. */
    for (kern = K_FREST; kern <= K_FRSQEST; kern++)
        for (c = 0; c < CGF_SS_CASES; c++) {
            for (s = 0; s < 4; s++)
                a.w[s] = CGF_SS[c * 4 + s];
            cgf_case(kern, CGF_TAG(kern, 11), a, zero, zero);
        }

    /* Class 12: fi with the estimate of its own RA in RB. The estimate
     * runs first and on its own; the record carries it as RB. */
    for (kern = K_FREST; kern <= K_FRSQEST; kern++)
        for (c = 0; c < CGF_SWEEP_CASES; c++) {
            for (s = 0; s < 4; s++)
                a.w[s] = cgf_sweep(c * 4 + s);
            est = cgf_helper(kern, a, zero, zero);
            cgf_case(K_FI, CGF_TAG(K_FI, 12), a, est, zero);
        }

    /* Class 13: fi on every ordered pair of the shared single set.
     * Pair m is (CGF_SS[i], CGF_SS[j]) with i = m mod 20 and
     * j = (m / 20 + i) mod 20, which runs over all 400 ordered pairs
     * and gives the four slots of a case four different values. i and
     * jb = m / 20 run as counters, so no case needs a division. */
    i = 0;
    jb = 0;
    for (c = 0; c < CGF_PAIR_CASES; c++) {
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
        cgf_case(K_FI, CGF_TAG(K_FI, 13), a, b, zero);
    }

    /* Class 14: fesd on the shared single set. Each doubleword slot
     * holds one value in its left word and a nonzero filler in its
     * right word, which the form ignores. */
    for (c = 0; c < CGF_FESD_CASES; c++) {
        for (s = 0; s < 2; s++) {
            a.w[s * 2] = CGF_SS[c * 2 + s];
            a.w[s * 2 + 1] = cgf_filler(c * 2 + s);
        }
        cgf_case(K_FESD, CGF_TAG(K_FESD, 14), a, zero, zero);
    }
}

#endif /* CGF_TABLE_H */
