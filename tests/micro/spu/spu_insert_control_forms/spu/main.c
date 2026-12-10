/* SPU program for spu_insert_control_forms: what the SPU computes for
 * the eight instructions that build a shuffle control for inserting a
 * byte, halfword, word or doubleword at an address inside a quadword --
 * cbd, chd, cwd, cdd (d-form) and cbx, chx, cwx, cdx (x-form)
 * [SPU-ISA p:40-47], whose created masks are tabulated at
 * [SPU-ISA p:265].
 *
 * Each case
 *   1. loads RA, and RB for an x-form, with the quadwords its
 *      instruction reads, and loads RT with the poison CGOV_POISON,
 *      which no form under test reads, so a slot a form fails to write
 *      shows as poison in the result;
 *   2. runs exactly one instruction under test, nothing else;
 *   3. records the instruction word that ran, every input quadword it
 *      read and the whole 128-bit result.
 *
 * The instruction word is not reconstructed: the harness takes the
 * address of the instruction under test with an ila of the label in
 * front of it and reads the word back out of the local store, so the
 * record carries the very word the SPU executed, I7 field and all. A
 * replay rebuilds the case from that word and the recorded inputs.
 *
 * Case order, which is the record order; spu/cases.h holds the tables
 * and names every class:
 *
 *   [0 .. 1024)     the I7 sweep: for cbd, chd, cwd and cdd in turn,
 *                   each of the 128 I7 encodings on each of the 2 RA
 *                   values of CGOV_RA_I7_SWEEP
 *   [1024 .. 1424)  the RA sweep: for cbd, chd, cwd and cdd in turn,
 *                   each of the 5 I7 values of CGOV_I7_RA_SWEEP on each
 *                   of the 20 RA values of CGOV_RA_SWEEP
 *   [1424 .. 1456)  the d-form wrap cases: for cbd, chd, cwd and cdd in
 *                   turn, the 8 entries of CGOV_D_WRAP
 *   [1456 .. 1492)  the unaligned d-form positions: for chd, cwd and
 *                   cdd in turn, the 12 I7 values of
 *                   CGOV_I7_UNALIGNED on CGOV_RA_UNALIGNED
 *   [1492 .. 2516)  the x-form pair sweep: for cbx, chx, cwx and cdx in
 *                   turn, every one of the 256 pairs of the low four
 *                   bits of RA (major) and RB (minor)
 *   [2516 .. 2548)  the x-form high-bit and carry pairs: for cbx, chx,
 *                   cwx and cdx in turn, the 8 entries of CGOV_X_HIGH
 *   [2548 .. 2584)  the unaligned x-form positions: for chx, cwx and
 *                   cdx in turn, the 12 RB values of CGOV_X_UNALIGNED
 *                   on CGOV_X_UNALIGNED_RA
 *
 * spu/pack.h holds the record and payload layout, and packs and moves
 * the records: one DMA part every CGOV_PART_RECORDS records, so the
 * records never have to be held in the local store at once.
 */

#include <spu_intrinsics.h>
#include <spu_mfcio.h>
#include <sys/spu_thread.h>

#include "cases.h"

#define DMA_TAG 0

/* The PPU result buffer, from the thread argument. */
static unsigned long long out_ea;

#define CGOV_PACK_FLUSH(words, part, nrec)                                 \
    do {                                                                   \
        mfc_put((void *)(words),                                           \
                out_ea + CGOV_HEADER_BYTES                                 \
                    + (unsigned long long)(part) * CGOV_PART_BYTES,        \
                (nrec) * CGOV_REC_BYTES, DMA_TAG, 0, 0);                   \
        mfc_write_tag_mask(1u << DMA_TAG);                                 \
        mfc_read_tag_status_all();                                         \
    } while (0)

#define CGOV_PACK_IMPL
#include "pack.h"

#define STR_(x) #x
#define STR(x) STR_(x)

static struct cgov_packer packer;

static const vec_uint4 poison = { CGOV_POISON };
static const vec_uint4 zeroq = { 0u, 0u, 0u, 0u };

#define Q_ENTRY(NAME, A, B, C, D) { A, B, C, D },
static const vec_uint4 ra_i7_sweep[CGOV_RA_I7_SWEEP_COUNT] = {
    CGOV_RA_I7_SWEEP(Q_ENTRY)
};
static const vec_uint4 ra_sweep[CGOV_RA_SWEEP_COUNT] = {
    CGOV_RA_SWEEP(Q_ENTRY)
};
static const vec_uint4 ra_unaligned = { CGOV_RA_UNALIGNED };
static const vec_uint4 x_unaligned_ra = { CGOV_X_UNALIGNED_RA };
static const vec_uint4 x_pair_ra_base = { 0u, CGOV_X_RA_SLOTS };
static const vec_uint4 x_pair_rb_base = { 0u, CGOV_X_RB_SLOTS };

static inline vec_uint4 qw(unsigned int a, unsigned int b,
                           unsigned int c, unsigned int d)
{
    vec_uint4 v = { a, b, c, d };

    return v;
}

/* The local store is the instruction memory too, so the word at the
 * address of an instruction is its encoding. */
static inline unsigned int word_at(unsigned int lsa)
{
    return *(const volatile unsigned int *)(unsigned long)lsa;
}

static void __attribute__((noinline)) emit(unsigned int word,
                                           vec_uint4 ra,
                                           vec_uint4 rb,
                                           vec_uint4 res)
{
    cgov_rec r;

    r.w[0] = word;
    r.w[1] = packer.total;
    r.w[2] = 0;
    r.w[3] = 0;
    __builtin_memcpy(&r.w[4], &ra, 16);
    __builtin_memcpy(&r.w[8], &rb, 16);
    __builtin_memcpy(&r.w[12], &res, 16);
    cgov_pack(&packer, &r);
}

/* One d-form case. RT holds the poison when the instruction runs, and
 * the instruction is the only one between the loads of its inputs and
 * the read of its result. */
#define RUN_D(MN, IMMSTR, RAQ)                                             \
    do {                                                                   \
        unsigned int wa_;                                                  \
        vec_uint4 rt_ = poison;                                            \
        vec_uint4 ra_ = (RAQ);                                             \
        __asm__ volatile ("ila %0, 1f\n"                                   \
                          "1:\t" MN " %1, " IMMSTR "(%2)"                 \
                          : "=&r"(wa_), "+&r"(rt_) : "r"(ra_));            \
        emit(word_at(wa_), ra_, zeroq, rt_);                               \
    } while (0)

/* One x-form case. A d-form reads no RB, so its record holds a zero RB;
 * an x-form's RB is recorded whole. */
#define RUN_X(MN, RAQ, RBQ)                                                \
    do {                                                                   \
        unsigned int wa_;                                                  \
        vec_uint4 rt_ = poison;                                            \
        vec_uint4 ra_ = (RAQ);                                             \
        vec_uint4 rb_ = (RBQ);                                             \
        __asm__ volatile ("ila %0, 1f\n"                                   \
                          "1:\t" MN " %1, %2, %3"                         \
                          : "=&r"(wa_), "+&r"(rt_) : "r"(ra_), "r"(rb_));  \
        emit(word_at(wa_), ra_, rb_, rt_);                                 \
    } while (0)

/* One I7 encoding over the two RA values of the I7 sweep. */
#define C_I7SWEEP(IMM)                                                     \
    do {                                                                   \
        unsigned int k_;                                                   \
        for (k_ = 0; k_ < CGOV_RA_I7_SWEEP_COUNT; k_++)                    \
            RUN_D(MNEM, STR(IMM), ra_i7_sweep[k_]);                        \
    } while (0);

/* One I7 value over the twenty RA values of the RA sweep. */
#define C_RASWEEP(IMM)                                                     \
    do {                                                                   \
        unsigned int k_;                                                   \
        for (k_ = 0; k_ < CGOV_RA_SWEEP_COUNT; k_++)                       \
            RUN_D(MNEM, STR(IMM), ra_sweep[k_]);                           \
    } while (0);

#define C_WRAP(NAME, A, B, C, D, IMM) RUN_D(MNEM, STR(IMM), qw(A, B, C, D));

#define C_DUNALIGNED(IMM) RUN_D(MNEM, STR(IMM), ra_unaligned);

/* Every one of the 256 pairs of the low four bits of RA and RB, with
 * the other three slots of each holding nonzero values. */
#define C_XPAIRS                                                           \
    do {                                                                   \
        unsigned int a_, b_;                                               \
        for (a_ = 0; a_ < 16; a_++)                                        \
            for (b_ = 0; b_ < 16; b_++)                                    \
                RUN_X(MNEM, spu_insert(a_, x_pair_ra_base, 0),             \
                            spu_insert(b_, x_pair_rb_base, 0));            \
    } while (0)

#define C_XHIGH(NAME, AW, BW)                                              \
    RUN_X(MNEM, qw(AW, 0u, 0u, 0u), qw(BW, 0u, 0u, 0u));

#define C_XUNALIGNED(NAME, BW)                                             \
    RUN_X(MNEM, x_unaligned_ra, qw(BW, CGOV_X_UNALIGNED_RB_SLOTS));

int main(unsigned long long spe_id,
         unsigned long long argp,
         unsigned long long envp)
{
    (void)spe_id;
    (void)envp;
    out_ea = argp;

    /* The I7 sweep: every one of the 128 encodings of the I7 field. */
#define MNEM "cbd"
    CGOV_I7_ALL(C_I7SWEEP)
#undef MNEM
#define MNEM "chd"
    CGOV_I7_ALL(C_I7SWEEP)
#undef MNEM
#define MNEM "cwd"
    CGOV_I7_ALL(C_I7SWEEP)
#undef MNEM
#define MNEM "cdd"
    CGOV_I7_ALL(C_I7SWEEP)
#undef MNEM

    /* The RA sweep: every value of the low four bits of RA, and the RA
     * classes the form must ignore bits of. */
#define MNEM "cbd"
    CGOV_I7_RA_SWEEP(C_RASWEEP)
#undef MNEM
#define MNEM "chd"
    CGOV_I7_RA_SWEEP(C_RASWEEP)
#undef MNEM
#define MNEM "cwd"
    CGOV_I7_RA_SWEEP(C_RASWEEP)
#undef MNEM
#define MNEM "cdd"
    CGOV_I7_RA_SWEEP(C_RASWEEP)
#undef MNEM

    /* Sums that wrap past 15 or fall below zero before the mask. */
#define MNEM "cbd"
    CGOV_D_WRAP(C_WRAP)
#undef MNEM
#define MNEM "chd"
    CGOV_D_WRAP(C_WRAP)
#undef MNEM
#define MNEM "cwd"
    CGOV_D_WRAP(C_WRAP)
#undef MNEM
#define MNEM "cdd"
    CGOV_D_WRAP(C_WRAP)
#undef MNEM

    /* Positions that are not aligned to the element size, so the low
     * bits chd, cwd and cdd clear are seen. */
#define MNEM "chd"
    CGOV_I7_UNALIGNED(C_DUNALIGNED)
#undef MNEM
#define MNEM "cwd"
    CGOV_I7_UNALIGNED(C_DUNALIGNED)
#undef MNEM
#define MNEM "cdd"
    CGOV_I7_UNALIGNED(C_DUNALIGNED)
#undef MNEM

    /* The x-form pair sweep. */
#define MNEM "cbx"
    C_XPAIRS;
#undef MNEM
#define MNEM "chx"
    C_XPAIRS;
#undef MNEM
#define MNEM "cwx"
    C_XPAIRS;
#undef MNEM
#define MNEM "cdx"
    C_XPAIRS;
#undef MNEM

    /* Preferred words with bits set above the low four, including pairs
     * whose 32-bit sum carries out of the word. */
#define MNEM "cbx"
    CGOV_X_HIGH(C_XHIGH)
#undef MNEM
#define MNEM "chx"
    CGOV_X_HIGH(C_XHIGH)
#undef MNEM
#define MNEM "cwx"
    CGOV_X_HIGH(C_XHIGH)
#undef MNEM
#define MNEM "cdx"
    CGOV_X_HIGH(C_XHIGH)
#undef MNEM

    /* Unaligned x-form positions. */
#define MNEM "chx"
    CGOV_X_UNALIGNED(C_XUNALIGNED)
#undef MNEM
#define MNEM "cwx"
    CGOV_X_UNALIGNED(C_XUNALIGNED)
#undef MNEM
#define MNEM "cdx"
    CGOV_X_UNALIGNED(C_XUNALIGNED)
#undef MNEM

    cgov_pack_end(&packer);

    spu_thread_exit(packer.total == CGOV_CASES ? 0 : 1);
    return 0;
}
