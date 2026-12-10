/* The case table of spu_insert_control_forms.
 *
 * Each list is a macro over its entries, so spu/main.c and
 * host_check.c walk the same table in the same order: main.c expands an
 * entry into one instruction under test, host_check.c expands it into
 * one expected record.
 *
 * A d-form entry's I7 field is written as a base plus an offset, which
 * the assembler evaluates; the field is signed, so the 128 encodings
 * are the values 0 to 63 and -64 to -1 and nothing else.
 *
 * Every quadword here is written as its four 32-bit slots. Slot 0 is
 * the preferred slot, the one the forms add [SPU-ISA p:40]; slots 1 to
 * 3 hold nonzero values in many entries, which the forms must ignore.
 */

#ifndef CGOV_INSERT_CTL_CASES_H
#define CGOV_INSERT_CTL_CASES_H

/* ---- the I7 field ---------------------------------------------- */

#define CGOV_R16(M, B)                                                  \
    M(B+0) M(B+1) M(B+2) M(B+3) M(B+4) M(B+5) M(B+6) M(B+7)             \
    M(B+8) M(B+9) M(B+10) M(B+11) M(B+12) M(B+13) M(B+14) M(B+15)

/* Every one of the 128 encodings of the I7 field, 0 to 63 then -64 to
 * -1, which is the field read as the two's complement value the form
 * sign-extends. */
#define CGOV_I7_ALL(M)                                                  \
    CGOV_R16(M, 0) CGOV_R16(M, 16) CGOV_R16(M, 32) CGOV_R16(M, 48)      \
    CGOV_R16(M, -64) CGOV_R16(M, -48) CGOV_R16(M, -32) CGOV_R16(M, -16)

#define CGOV_I7_ALL_COUNT 128

/* Zero, a small positive and a small negative value, and the field's
 * most positive and most negative values. */
#define CGOV_I7_RA_SWEEP(M)  M(0) M(3) M(-3) M(63) M(-64)
#define CGOV_I7_RA_SWEEP_COUNT 5

/* The I7 values that are not a multiple of 8, 4 or 2, so that the low
 * bits chd, cwd and cdd force to zero are seen even from an RA whose
 * own low four bits are zero. */
#define CGOV_I7_UNALIGNED(M)                                            \
    M(1) M(2) M(3) M(5) M(6) M(7) M(9) M(10) M(11) M(13) M(14) M(15)
#define CGOV_I7_UNALIGNED_COUNT 12

/* ---- the RA of the I7 sweep ------------------------------------ */

/* The two RA values every one of the 128 I7 encodings runs on: one
 * whose low four bits are zero, and one whose low four bits are not
 * zero and whose higher bits are set. Both carry nonzero slots 1 to 3.
 */
#define CGOV_RA_I7_SWEEP(M)                                              \
    M(ra_low0,  0x00000000u, 0x11111101u, 0x22222202u, 0x33333303u)      \
    M(ra_low7,  0xffffff07u, 0x44444404u, 0x55555505u, 0x66666606u)
#define CGOV_RA_I7_SWEEP_COUNT 2

/* ---- the RA sweep ---------------------------------------------- */

/* The shared RA classes for the preferred word: a small value whose low
 * four bits are each of 0 to 15; a value with bits set above the low
 * four, which the form must ignore; all ones; and the most negative
 * 32-bit value. Half of them carry nonzero slots 1 to 3. */
#define CGOV_RA_SWEEP(M)                                                 \
    M(ra_0,     0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u)      \
    M(ra_1,     0x00000001u, 0xa0a0a001u, 0xb0b0b002u, 0xc0c0c003u)      \
    M(ra_2,     0x00000002u, 0x00000000u, 0x00000000u, 0x00000000u)      \
    M(ra_3,     0x00000003u, 0xa0a0a003u, 0xb0b0b004u, 0xc0c0c005u)      \
    M(ra_4,     0x00000004u, 0x00000000u, 0x00000000u, 0x00000000u)      \
    M(ra_5,     0x00000005u, 0xa0a0a005u, 0xb0b0b006u, 0xc0c0c007u)      \
    M(ra_6,     0x00000006u, 0x00000000u, 0x00000000u, 0x00000000u)      \
    M(ra_7,     0x00000007u, 0xa0a0a007u, 0xb0b0b008u, 0xc0c0c009u)      \
    M(ra_8,     0x00000008u, 0x00000000u, 0x00000000u, 0x00000000u)      \
    M(ra_9,     0x00000009u, 0xa0a0a009u, 0xb0b0b00au, 0xc0c0c00bu)      \
    M(ra_10,    0x0000000au, 0x00000000u, 0x00000000u, 0x00000000u)      \
    M(ra_11,    0x0000000bu, 0xa0a0a00bu, 0xb0b0b00cu, 0xc0c0c00du)      \
    M(ra_12,    0x0000000cu, 0x00000000u, 0x00000000u, 0x00000000u)      \
    M(ra_13,    0x0000000du, 0xa0a0a00du, 0xb0b0b00eu, 0xc0c0c00fu)      \
    M(ra_14,    0x0000000eu, 0x00000000u, 0x00000000u, 0x00000000u)      \
    M(ra_15,    0x0000000fu, 0xa0a0a00fu, 0xb0b0b010u, 0xc0c0c011u)      \
    M(ra_ones,  0xffffffffu, 0x12345678u, 0x9abcdef0u, 0x0f1e2d3cu)      \
    M(ra_minint, 0x80000000u, 0x00000000u, 0x00000000u, 0x00000000u)     \
    M(ra_high0, 0x12340000u, 0x12340001u, 0x12340002u, 0x12340003u)      \
    M(ra_higha, 0xabcdef0au, 0x00000000u, 0x00000000u, 0x00000000u)
#define CGOV_RA_SWEEP_COUNT 20

/* ---- d-form sums that wrap or fall below zero ------------------ */

/* An RA and an I7 whose sum leaves the range 0 to 15 before the mask:
 * the first three wrap past 15, the next three fall below zero, and the
 * last two carry out of the 32-bit sum or cross zero from the most
 * negative value. */
#define CGOV_D_WRAP(M)                                                   \
    M(wrap_15_p1,   0x0000000fu, 0x7a7a7a01u, 0x6b6b6b02u, 0x5c5c5c03u, 1)    \
    M(wrap_15_p63,  0x0000000fu, 0x00000000u, 0x00000000u, 0x00000000u, 63)   \
    M(wrap_14_p3,   0x0000000eu, 0x7a7a7a04u, 0x6b6b6b05u, 0x5c5c5c06u, 3)    \
    M(under_0_m1,   0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, -1)   \
    M(under_1_m4,   0x00000001u, 0x7a7a7a07u, 0x6b6b6b08u, 0x5c5c5c09u, -4)   \
    M(under_8_m64,  0x00000008u, 0x00000000u, 0x00000000u, 0x00000000u, -64)  \
    M(carry_ones_p1, 0xffffffffu, 0x7a7a7a0au, 0x6b6b6b0bu, 0x5c5c5c0cu, 1)   \
    M(carry_min_m1, 0x80000000u, 0x00000000u, 0x00000000u, 0x00000000u, -1)
#define CGOV_D_WRAP_COUNT 8

/* The RA of the unaligned d-form cases: low four bits zero, higher bits
 * set, nonzero slots 1 to 3, so the position comes from the I7 alone. */
#define CGOV_RA_UNALIGNED 0x40000000u, 0x5555550bu, 0x6666660cu, 0x7777770du

/* ---- the x-form pair sweep ------------------------------------- */

/* Slots 1 to 3 of the RA and RB of every one of the 256 low-four-bit
 * pairs: nonzero, and different between RA and RB, so a form that read
 * the wrong slot would show. Slot 0 is the pair. */
#define CGOV_X_RA_SLOTS 0xa5a5a501u, 0x5a5a5a02u, 0xdeadbe03u
#define CGOV_X_RB_SLOTS 0x13131304u, 0x24242405u, 0x35353506u

/* ---- x-form preferred words above the low four bits ------------ */

/* RA and RB preferred words with bits set above the low four. The pairs
 * named carry_ have a 32-bit sum that carries out of the word. */
#define CGOV_X_HIGH(M)                                                   \
    M(high_f0_13,    0xfffffff0u, 0x00000013u)                           \
    M(high_7fff_1,   0x7fffffffu, 0x00000001u)                           \
    M(carry_ones_2,  0xffffffffu, 0x00000002u)                           \
    M(carry_min_min, 0x80000000u, 0x80000005u)                           \
    M(high_1234_a,   0x12340000u, 0x0000000au)                           \
    M(carry_fffe_3,  0xfffffffeu, 0x00000003u)                           \
    M(high_dead_feed, 0xdeadbeefu, 0xfeedf00du)                          \
    M(carry_f8_8,    0xfffffff8u, 0x00000008u)
#define CGOV_X_HIGH_COUNT 8

/* ---- unaligned x-form positions -------------------------------- */

/* The RB preferred words that are not a multiple of 8, 4 or 2, over an
 * RA whose low four bits are zero. */
#define CGOV_X_UNALIGNED(M)                                              \
    M(rb_1, 1) M(rb_2, 2) M(rb_3, 3) M(rb_5, 5) M(rb_6, 6) M(rb_7, 7)    \
    M(rb_9, 9) M(rb_10, 10) M(rb_11, 11) M(rb_13, 13) M(rb_14, 14)       \
    M(rb_15, 15)
#define CGOV_X_UNALIGNED_COUNT 12

#define CGOV_X_UNALIGNED_RA 0x10000000u, 0x00000000u, 0x00000000u, 0x00000000u
#define CGOV_X_UNALIGNED_RB_SLOTS 0x1a1a1a07u, 0x2b2b2b08u, 0x3c3c3c09u

/* ---- shared ----------------------------------------------------- */

/* The quadword every form under test finds in RT. No form reads it, so
 * a slot left at the poison is a slot the form failed to write. The
 * four words differ, and no byte is a shuffle control byte value a
 * created mask holds. */
#define CGOV_POISON 0xa1a2a3a4u, 0xb1b2b3b4u, 0xc1c2c3c4u, 0xd1d2d3d4u

/* The 32-bit instruction word of each form with zero register and
 * immediate fields: the 11-bit opcode in bits 0:10, then I7 or RB in
 * bits 11:17, RA in bits 18:24 and RT in bits 25:31
 * [SPU-ISA p:40-47]. */
#define CGOV_OP_CBD 0x3e800000u
#define CGOV_OP_CHD 0x3ea00000u
#define CGOV_OP_CWD 0x3ec00000u
#define CGOV_OP_CDD 0x3ee00000u
#define CGOV_OP_CBX 0x3a800000u
#define CGOV_OP_CHX 0x3aa00000u
#define CGOV_OP_CWX 0x3ac00000u
#define CGOV_OP_CDX 0x3ae00000u

/* The I7 field of a d-form sits 14 bits from the right. */
#define CGOV_I7_SHIFT 14
#define CGOV_I7_MASK  0x7fu

#endif /* CGOV_INSERT_CTL_CASES_H */
