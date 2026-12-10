/* SPU program for spu_constant_forms: what the SPU computes for the
 * constant-formation instructions ilh, ilhu, il, ila, iohl and fsmbi
 * [SPU-ISA p:50-55].
 *
 * Each case
 *   1. loads RT with the quadword the instruction is to find there: the
 *      poison CGOV_POISON for the five forms that read no register, so
 *      a slot a form fails to write shows, and the real RT input for
 *      iohl, which reads RT and ORs the immediate into it;
 *   2. runs exactly one instruction under test, nothing else;
 *   3. records the instruction word that ran, the RT it found and the
 *      whole 128-bit result.
 *
 * The instruction word is not reconstructed: the harness takes the
 * address of the instruction under test with an ila of the label in
 * front of it and reads the word back out of the local store, so the
 * record carries the very word the SPU executed, immediate field and
 * all. A replay rebuilds the case from that word alone.
 *
 * Case order, which is the record order; spu/cases.h holds the tables
 * and names every class:
 *
 *   [0 .. 27)     ilh    over CGOV_I16_LIST
 *   [27 .. 54)    ilhu   over CGOV_I16_LIST
 *   [54 .. 81)    il     over CGOV_I16_LIST
 *   [81 .. 108)   ila    over CGOV_I18_LIST
 *   [108 .. 243)  iohl   over CGOV_I16_LIST (major) x CGOV_RT_LIST (minor)
 *   [243 .. 247)  iohl   over CGOV_IOHL_EXTRA_LIST, each on CGOV_IOHL_EXTRA_RT
 *   [247 .. 285)  fsmbi  over CGOV_FSMBI_LIST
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

#define RT_ENTRY(NAME, A, B, C, D) { A, B, C, D },
static const vec_uint4 rt_tab[CGOV_RT_COUNT] = { CGOV_RT_LIST(RT_ENTRY) };
static const vec_uint4 extra_rt = { CGOV_IOHL_EXTRA_RT };

/* The local store is the instruction memory too, so the word at the
 * address of an instruction is its encoding. */
static inline unsigned int word_at(unsigned int lsa)
{
    return *(const volatile unsigned int *)(unsigned long)lsa;
}

static void __attribute__((noinline)) emit(unsigned int word,
                                           vec_uint4 pre,
                                           vec_uint4 res)
{
    cgov_rec r;

    r.w[0] = word;
    r.w[1] = packer.total;
    r.w[2] = 0;
    r.w[3] = 0;
    __builtin_memcpy(&r.w[4], &pre, 16);
    __builtin_memcpy(&r.w[8], &res, 16);
    cgov_pack(&packer, &r);
}

/* One case of a form that reads no register: RT holds the poison when
 * the instruction runs, and the instruction is the only one between the
 * load of the poison and the read of the result. */
#define RUN_I(MN, IMM)                                                     \
    do {                                                                   \
        unsigned int wa_;                                                  \
        vec_uint4 rt_ = poison;                                            \
        __asm__ volatile ("ila %0, 1f\n"                                   \
                          "1:\t" MN " %1, " STR(IMM)                      \
                          : "=&r"(wa_), "+&r"(rt_));                       \
        emit(word_at(wa_), poison, rt_);                                   \
    } while (0)

/* One iohl case: RT holds the recorded input when the instruction runs,
 * and the instruction ORs the immediate into it in place. */
#define RUN_IOHL(IMM, INQ)                                                 \
    do {                                                                   \
        unsigned int wa_;                                                  \
        vec_uint4 in_ = (INQ);                                             \
        vec_uint4 rt_ = in_;                                               \
        __asm__ volatile ("ila %0, 1f\n"                                   \
                          "1:\tiohl %1, " STR(IMM)                        \
                          : "=&r"(wa_), "+&r"(rt_));                       \
        emit(word_at(wa_), in_, rt_);                                      \
    } while (0)

#define CASE_ILH(NAME, IMM)   RUN_I("ilh", IMM);
#define CASE_ILHU(NAME, IMM)  RUN_I("ilhu", IMM);
#define CASE_IL(NAME, IMM)    RUN_I("il", IMM);
#define CASE_ILA(NAME, IMM)   RUN_I("ila", IMM);
#define CASE_FSMBI(NAME, IMM) RUN_I("fsmbi", IMM);

#define CASE_IOHL(NAME, IMM)                                               \
    do {                                                                   \
        unsigned int k_;                                                   \
        for (k_ = 0; k_ < CGOV_RT_COUNT; k_++)                             \
            RUN_IOHL(IMM, rt_tab[k_]);                                     \
    } while (0);

#define CASE_IOHL_EXTRA(NAME, IMM) RUN_IOHL(IMM, extra_rt);

int main(unsigned long long spe_id,
         unsigned long long argp,
         unsigned long long envp)
{
    (void)spe_id;
    (void)envp;
    out_ea = argp;

    CGOV_I16_LIST(CASE_ILH)
    CGOV_I16_LIST(CASE_ILHU)
    CGOV_I16_LIST(CASE_IL)
    CGOV_I18_LIST(CASE_ILA)
    CGOV_I16_LIST(CASE_IOHL)
    CGOV_IOHL_EXTRA_LIST(CASE_IOHL_EXTRA)
    CGOV_FSMBI_LIST(CASE_FSMBI)

    cgov_pack_end(&packer);

    spu_thread_exit(packer.total == CGOV_CASES ? 0 : 1);
    return 0;
}
