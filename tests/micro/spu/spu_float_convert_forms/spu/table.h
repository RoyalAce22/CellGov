/* The case table of spu_float_convert_forms: the conversions between
 * integers and single precision, csflt, cuflt, cflts and cfltu.
 *
 * Each form carries an 8-bit immediate field that encodes a scale from
 * 0 to 127: for csflt and cuflt the scale is 155 minus the field, and
 * for cflts and cfltu it is 173 minus the field [SPU-ISA p:220]
 * [SPU-ISA p:221] [SPU-ISA p:222] [SPU-ISA p:223]. csflt and cuflt
 * divide by 2^scale, cflts and cfltu multiply by it and saturate. So
 * one form is 128 instructions, one per scale: spu/ops.S holds a kernel
 * for each, and the record carries the instruction word that ran, which
 * holds the field.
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
 * Each form works on each of the four word slots on its own
 * [SPU-ISA p:196 s:9.1], so one case carries four independent inputs,
 * one per slot, and the four slots of RA hold four different values: a
 * result taken from the wrong slot shows. Over the cases of a form
 * every slot position carries every value of the input set.
 *
 * Case groups, in the order the program runs them:
 *
 *   class 24  csflt and cuflt at every scale from 0 to 127, each on the
 *             most positive word, the most negative word and two values
 *             with more than 24 significant bits: 128 cases a form
 *   class 25  csflt and cuflt at eight scales, both ends of the range
 *             among them, on every value of the integer input set; at
 *             the large scales the results fall below the smallest
 *             normal magnitude: 5 cases a scale, 40 cases a form
 *   class 26  cflts and cfltu at every scale from 0 to 127, each on
 *             one, a value with a fraction, the smallest normal
 *             magnitude and a negative value: 128 cases a form
 *   class 27  cflts and cfltu at eight scales, both ends of the range
 *             among them, on every value of the float input set, so
 *             each value is seen below, at and above the saturation
 *             bound: 8 cases a scale, 64 cases a form
 *
 * 2 * (128 + 40) + 2 * (128 + 64) = 720 cases.
 */

#ifndef CGF_TABLE_H
#define CGF_TABLE_H

#include "pack.h"

/* The form indices, which the tag carries. */
enum {
    K_CSFLT = 0,    /* csflt $3,$3,scale   signed word to single
                     *                     [SPU-ISA p:220] */
    K_CUFLT,        /* cuflt $3,$3,scale   unsigned word to single
                     *                     [SPU-ISA p:222] */
    K_CFLTS,        /* cflts $3,$3,scale   single to signed word
                     *                     [SPU-ISA p:221] */
    K_CFLTU,        /* cfltu $3,$3,scale   single to unsigned word
                     *                     [SPU-ISA p:223] */
    K_FORMS
};

#define CGF_SCALES 128

/* spu/ops.S lays the kernels out as 128 scales a form, in the form
 * order above, two words each: the instruction, then bi $0. */
#define CGF_KERN(form, scale) ((form) * CGF_SCALES + (scale))

#define CGF_TAG(form, cls) (((form) << 16) | (cls))

/* The independent lanes of a form's result: 1 means the four word
 * slots. */
static unsigned char __attribute__((unused)) cgf_lanes(unsigned int kern)
{
    (void)kern;
    return 1;
}

/* Which input quadwords a form reads: bit 0 RA. Each of these forms
 * reads RA and its immediate field, nothing else. */
static unsigned char __attribute__((unused)) cgf_inputs(unsigned int kern)
{
    (void)kern;
    return 1;
}

/* Which input quadwords must hold a different operand in every lane. */
static unsigned char __attribute__((unused)) cgf_distinct(unsigned int kern)
{
    (void)kern;
    return 1;
}

/* No group here is an ordered-pair grid: each of these forms takes one
 * operand quadword and an immediate, not a pair. */
static unsigned int __attribute__((unused)) cgf_grid_mult(unsigned int form,
                                                          unsigned int cls)
{
    (void)form;
    (void)cls;
    return 0;
}

/* The integer input set of csflt and cuflt, 20 word values:
 *
 *   0      zero
 *   1      one
 *   2      all ones, which is minus one as a signed word
 *   3,4    a small positive and a small negative value
 *   5,6,7  powers of two
 *   8      2^24 - 1, the largest value with 24 significant bits
 *   9,10   values with more than 24 significant bits
 *   11,12  negative values with more than 24 significant bits
 *   13     the most positive signed word
 *   14,15  the most negative signed word and that plus one
 *   16     bit 0 and some low bits set, a large unsigned value
 *   17     minus 2^30
 *   18,19  two more values with every bit of the fraction in play
 */
#define CGF_NII 20
static const unsigned int CGF_II[CGF_NII] = {
    0x00000000u,
    0x00000001u,
    0xffffffffu,
    0x00000007u,
    0xfffffff7u,
    0x00000010u,
    0x00010000u,
    0x40000000u,
    0x00ffffffu,
    0x01000001u,
    0x01234567u,
    0xfedcba99u,
    0xfeffffffu,
    0x7fffffffu,
    0x80000000u,
    0x80000001u,
    0x80000003u,
    0xc0000000u,
    0x7ffffffeu,
    0x12345678u
};

/* The float input set of cflts and cfltu: the shared single-precision
 * operand set, 20 values, and twelve more.
 *
 *   0,1    positive and negative zero
 *   2,3,4  one, minus one and a power of two above one
 *   5,6    a positive and a negative value below one in magnitude
 *   7,8    a positive and a negative value exactly halfway between two
 *          integers
 *   9,10   a positive and a negative value whose fraction field has all
 *          23 bits significant
 *   11     2^24 + 2
 *   12     the smallest normal magnitude
 *   13     a denormal, which the extended-range mode reads as zero
 *          [SPU-ISA p:196 s:9.1]
 *   14     the largest IEEE finite magnitude
 *   15,16  the patterns IEEE reads as positive and negative infinity
 *   17     the pattern IEEE reads as a NaN
 *   18,19  the largest extended-range magnitude, positive and negative
 *   20..25 just below, at and just above 2^31 and 2^32
 *   26,27  minus 2^31 and just below it
 *   28,29  a positive and a negative value with a fraction, which
 *          truncate toward zero
 *   30,31  two more negative values, which the unsigned form saturates
 *          to zero
 */
#define CGF_NSS 20
#define CGF_NFI 32
static const unsigned int CGF_FI[CGF_NFI] = {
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
    0x7fffffffu, 0xffffffffu,
    0x4effffffu, 0x4f000000u, 0x4f000001u,
    0x4f7fffffu, 0x4f800000u, 0x4f800001u,
    0xcf000000u, 0xcf000001u,
    0x4048f5c3u, 0xc048f5c3u,
    0xbf99999au, 0xc0000001u
};

/* The four integer values every scale of class 24 is run on: the most
 * positive and the most negative word and two values with more than 24
 * significant bits. */
static const unsigned int CGF_I4[4] = {
    0x7fffffffu, 0x80000000u, 0x01234567u, 0xfedcba99u
};

/* The four float values every scale of class 26 is run on: one, a value
 * with a fraction, the smallest normal magnitude, which is nonzero only
 * at the largest scales, and a negative value. */
static const unsigned int CGF_F4[4] = {
    0x3f800000u, 0x4048f5c3u, 0x00800000u, 0xc048f5c3u
};

/* The eight scales of classes 25 and 27, both ends of the range among
 * them. */
#define CGF_NSC 8
static const unsigned int CGF_SC[CGF_NSC] = { 0, 1, 23, 24, 31, 64, 126, 127 };

#define CGF_II_CASES (CGF_NII / 4)
#define CGF_FI_CASES (CGF_NFI / 4)

#define CGF_CASES (2 * (CGF_SCALES + CGF_NSC * CGF_II_CASES) \
                   + 2 * (CGF_SCALES + CGF_NSC * CGF_FI_CASES))

#ifndef CGF_EXPECT
#define CGF_EXPECT(kern, tag, a, b, c, r) ((void)0)
#endif

/* Run one case: the kernel reads RA in $3, and the record holds the
 * instruction word, which carries the immediate field, the input
 * quadword and the whole result. */
static void cgf_case(unsigned int kern, unsigned int tag, cgq a, cgq b, cgq c)
{
    cgq r = cgf_run(kern, a, b, c);

    CGF_EXPECT(kern, tag, a, b, c, r);
    cgf_pack(cgf_instr(kern), tag, a, b, c, r);
}

static void cgf_run_cases(void)
{
    unsigned int form, sc, c, s;
    cgq a, zero;

    for (s = 0; s < 4; s++)
        zero.w[s] = 0;

    /* Class 24: csflt and cuflt at every scale. */
    for (form = K_CSFLT; form <= K_CUFLT; form++)
        for (sc = 0; sc < CGF_SCALES; sc++) {
            for (s = 0; s < 4; s++)
                a.w[s] = CGF_I4[s];
            cgf_case(CGF_KERN(form, sc), CGF_TAG(form, 24), a, zero, zero);
        }

    /* Class 25: csflt and cuflt on the whole integer input set, at
     * eight scales. */
    for (form = K_CSFLT; form <= K_CUFLT; form++)
        for (sc = 0; sc < CGF_NSC; sc++)
            for (c = 0; c < CGF_II_CASES; c++) {
                for (s = 0; s < 4; s++)
                    a.w[s] = CGF_II[c * 4 + s];
                cgf_case(CGF_KERN(form, CGF_SC[sc]), CGF_TAG(form, 25),
                         a, zero, zero);
            }

    /* Class 26: cflts and cfltu at every scale. */
    for (form = K_CFLTS; form <= K_CFLTU; form++)
        for (sc = 0; sc < CGF_SCALES; sc++) {
            for (s = 0; s < 4; s++)
                a.w[s] = CGF_F4[s];
            cgf_case(CGF_KERN(form, sc), CGF_TAG(form, 26), a, zero, zero);
        }

    /* Class 27: cflts and cfltu on the whole float input set, at eight
     * scales. */
    for (form = K_CFLTS; form <= K_CFLTU; form++)
        for (sc = 0; sc < CGF_NSC; sc++)
            for (c = 0; c < CGF_FI_CASES; c++) {
                for (s = 0; s < 4; s++)
                    a.w[s] = CGF_FI[c * 4 + s];
                cgf_case(CGF_KERN(form, CGF_SC[sc]), CGF_TAG(form, 27),
                         a, zero, zero);
            }
}

#endif /* CGF_TABLE_H */
