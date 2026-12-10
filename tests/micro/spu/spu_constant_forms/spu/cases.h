/* The case table of spu_constant_forms.
 *
 * Each list is a macro over its entries, so spu/main.c and
 * host_check.c walk the same table in the same order: main.c expands an
 * entry into one instruction under test, host_check.c expands it into
 * one expected record.
 *
 * The immediate of an entry is written as a signed decimal that fits
 * the field the assembler checks: [-32768, 32767] for an I16 field
 * (il rejects anything else) and [0, 262143] for the I18 field of ila.
 * The hex value the field then holds is in the comment, and the record's
 * instruction word carries it.
 */

#ifndef CGOV_CONST_FORMS_CASES_H
#define CGOV_CONST_FORMS_CASES_H

/* The shared I16 classes: zero; one; all sixteen bits; the most
 * positive and the most negative signed value; each of the sixteen
 * single-bit values; high byte set with low byte clear and the reverse;
 * and four mixed values. 27 entries. */
#define CGOV_I16_LIST(M)                 \
    M(zero,        0)       /* 0x0000 */ \
    M(one,         1)       /* 0x0001 */ \
    M(all_bits,    -1)      /* 0xffff */ \
    M(max_pos,     32767)   /* 0x7fff */ \
    M(max_neg,     -32768)  /* 0x8000 */ \
    M(bit0,        1)       /* 0x0001 */ \
    M(bit1,        2)       /* 0x0002 */ \
    M(bit2,        4)       /* 0x0004 */ \
    M(bit3,        8)       /* 0x0008 */ \
    M(bit4,        16)      /* 0x0010 */ \
    M(bit5,        32)      /* 0x0020 */ \
    M(bit6,        64)      /* 0x0040 */ \
    M(bit7,        128)     /* 0x0080 */ \
    M(bit8,        256)     /* 0x0100 */ \
    M(bit9,        512)     /* 0x0200 */ \
    M(bit10,       1024)    /* 0x0400 */ \
    M(bit11,       2048)    /* 0x0800 */ \
    M(bit12,       4096)    /* 0x1000 */ \
    M(bit13,       8192)    /* 0x2000 */ \
    M(bit14,       16384)   /* 0x4000 */ \
    M(bit15,       -32768)  /* 0x8000 */ \
    M(hi_byte,     -256)    /* 0xff00 */ \
    M(lo_byte,     255)     /* 0x00ff */ \
    M(mix_1234,    4660)    /* 0x1234 */ \
    M(mix_a5a5,    -23131)  /* 0xa5a5 */ \
    M(mix_5a5a,    23130)   /* 0x5a5a */ \
    M(mix_dead,    -8531)   /* 0xdead */

#define CGOV_I16_COUNT 27

/* The I18 classes of ila, whose field is unsigned: zero; one; all
 * eighteen bits; each of the eighteen single-bit values; the top field
 * bit, which is not a sign bit; bit 15 alone, with the two top field
 * bits clear, which a sign-extending reading gets wrong; and four mixed
 * values. 27 entries. */
#define CGOV_I18_LIST(M)                     \
    M(zero,        0)          /* 0x00000 */ \
    M(one,         1)          /* 0x00001 */ \
    M(all_bits,    262143)     /* 0x3ffff */ \
    M(bit0,        1)          /* 0x00001 */ \
    M(bit1,        2)          /* 0x00002 */ \
    M(bit2,        4)          /* 0x00004 */ \
    M(bit3,        8)          /* 0x00008 */ \
    M(bit4,        16)         /* 0x00010 */ \
    M(bit5,        32)         /* 0x00020 */ \
    M(bit6,        64)         /* 0x00040 */ \
    M(bit7,        128)        /* 0x00080 */ \
    M(bit8,        256)        /* 0x00100 */ \
    M(bit9,        512)        /* 0x00200 */ \
    M(bit10,       1024)       /* 0x00400 */ \
    M(bit11,       2048)       /* 0x00800 */ \
    M(bit12,       4096)       /* 0x01000 */ \
    M(bit13,       8192)       /* 0x02000 */ \
    M(bit14,       16384)      /* 0x04000 */ \
    M(bit15,       32768)      /* 0x08000 */ \
    M(bit16,       65536)      /* 0x10000 */ \
    M(bit17,       131072)     /* 0x20000 */ \
    M(top_bit,     131072)     /* 0x20000 */ \
    M(bit15_only,  32768)      /* 0x08000 */ \
    M(mix_12345,   74565)      /* 0x12345 */ \
    M(mix_2aaaa,   174762)     /* 0x2aaaa */ \
    M(mix_15555,   87381)      /* 0x15555 */ \
    M(mix_3dead,   253613)     /* 0x3dead */

#define CGOV_I18_COUNT 27

/* The I16 classes of fsmbi, which turns each bit into one result byte:
 * zero and all sixteen bits; each of the sixteen single-bit values;
 * bits set in pairs, in fours and in eights, which make halfword, word
 * and doubleword masks; alternating bits in both phases; and four
 * irregular values. 38 entries. */
#define CGOV_FSMBI_LIST(M)               \
    M(zero,        0)       /* 0x0000 */ \
    M(all_bits,    -1)      /* 0xffff */ \
    M(bit0,        1)       /* 0x0001 */ \
    M(bit1,        2)       /* 0x0002 */ \
    M(bit2,        4)       /* 0x0004 */ \
    M(bit3,        8)       /* 0x0008 */ \
    M(bit4,        16)      /* 0x0010 */ \
    M(bit5,        32)      /* 0x0020 */ \
    M(bit6,        64)      /* 0x0040 */ \
    M(bit7,        128)     /* 0x0080 */ \
    M(bit8,        256)     /* 0x0100 */ \
    M(bit9,        512)     /* 0x0200 */ \
    M(bit10,       1024)    /* 0x0400 */ \
    M(bit11,       2048)    /* 0x0800 */ \
    M(bit12,       4096)    /* 0x1000 */ \
    M(bit13,       8192)    /* 0x2000 */ \
    M(bit14,       16384)   /* 0x4000 */ \
    M(bit15,       -32768)  /* 0x8000 */ \
    M(pair_hw0,    -16384)  /* 0xc000 */ \
    M(pair_hw1,    12288)   /* 0x3000 */ \
    M(pair_hw2,    3072)    /* 0x0c00 */ \
    M(pair_hw3,    768)     /* 0x0300 */ \
    M(pair_hw4,    192)     /* 0x00c0 */ \
    M(pair_hw5,    48)      /* 0x0030 */ \
    M(pair_hw6,    12)      /* 0x000c */ \
    M(pair_hw7,    3)       /* 0x0003 */ \
    M(four_w0,     -4096)   /* 0xf000 */ \
    M(four_w1,     3840)    /* 0x0f00 */ \
    M(four_w2,     240)     /* 0x00f0 */ \
    M(four_w3,     15)      /* 0x000f */ \
    M(eight_dw0,   -256)    /* 0xff00 */ \
    M(eight_dw1,   255)     /* 0x00ff */ \
    M(alt_aaaa,    -21846)  /* 0xaaaa */ \
    M(alt_5555,    21845)   /* 0x5555 */ \
    M(odd_1234,    4660)    /* 0x1234 */ \
    M(odd_dead,    -8531)   /* 0xdead */ \
    M(odd_6db6,    28086)   /* 0x6db6 */ \
    M(odd_9249,    -28087)  /* 0x9249 */

#define CGOV_FSMBI_COUNT 38

/* The RT inputs of iohl, which reads RT and writes the result back into
 * it: zero; all ones; the high half of every word set and the low half
 * clear; the low half set and the high half clear; and a quadword whose
 * four words all differ. 5 entries. */
#define CGOV_RT_LIST(M)                                                 \
    M(rt_zero,     0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u)   \
    M(rt_ones,     0xffffffffu, 0xffffffffu, 0xffffffffu, 0xffffffffu)   \
    M(rt_hi_half,  0xffff0000u, 0xffff0000u, 0xffff0000u, 0xffff0000u)   \
    M(rt_lo_half,  0x0000ffffu, 0x0000ffffu, 0x0000ffffu, 0x0000ffffu)   \
    M(rt_mixed,    0x01234567u, 0x89abcdefu, 0xdeadbeefu, 0x0f0f0f0fu)

#define CGOV_RT_COUNT 5

/* iohl with the immediate's top bit set, over an RT whose high halves
 * are all clear and whose words differ: a form that sign-extended the
 * immediate would set those high halves. 4 entries, each over
 * CGOV_IOHL_EXTRA_RT. */
#define CGOV_IOHL_EXTRA_LIST(M)          \
    M(top_8000,    -32768)  /* 0x8000 */ \
    M(top_8001,    -32767)  /* 0x8001 */ \
    M(top_c000,    -16384)  /* 0xc000 */ \
    M(top_ffff,    -1)      /* 0xffff */

#define CGOV_IOHL_EXTRA_COUNT 4
#define CGOV_IOHL_EXTRA_RT 0x00001111u, 0x00002222u, 0x00000000u, 0x0000ffffu

/* The quadword every form under test finds in RT, so a slot the form
 * fails to write shows. The four words differ, so does every byte
 * pair, and no byte is 0x00 or 0xff. */
#define CGOV_POISON 0xa1a2a3a4u, 0xb1b2b3b4u, 0xc1c2c3c4u, 0xd1d2d3d4u

/* The 32-bit instruction word of each form with a zero immediate field
 * and RT = 0: the 9-bit opcode in bits 0:8 (bits 0:6 for ila), the
 * immediate in the field below it, RT in bits 25:31 [SPU-ISA p:50-55]. */
#define CGOV_OP_ILH   0x41800000u
#define CGOV_OP_ILHU  0x41000000u
#define CGOV_OP_IL    0x40800000u
#define CGOV_OP_ILA   0x42000000u
#define CGOV_OP_IOHL  0x60800000u
#define CGOV_OP_FSMBI 0x32800000u

/* The immediate field of every form under test starts at bit 25 - 7
 * counted from the right, that is, it is shifted left by 7. */
#define CGOV_IMM_SHIFT 7

#endif /* CGOV_CONST_FORMS_CASES_H */
