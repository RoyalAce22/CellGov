/* PPU probe: when an mfvscr or an mffs issues after a store in a 4 KB
 * block that the data ERAT does not hold, against the same store in a
 * block it holds. Each loop runs a fixed body ITER times between two
 * time-base reads, REPS times, and records the smallest and the largest
 * delta. The loop branch is bdnz.
 *
 * The data ERAT has 32 classes of 2 ways, and the low 5 bits of an
 * address's 4 KB block number pick the class. A user page is 64 KB or
 * 1 MB, so the effective and the real address agree in the low 16 bits.
 * Both buffers are 64 KB aligned.
 *
 *   M   4 sites of a 512 KB buffer 128 KB apart, each 12 KB into its
 *       128 KB. The 4 blocks share 1 ERAT class, so each store misses
 *       the ERAT.
 *   J   4 sites of a 32 KB buffer 8 KB apart, each 4 KB into its 8 KB.
 *       The 4 blocks are in 4 classes, so each store hits the ERAT.
 *
 * r14 and f14 hold zero. "li" is a run of 16 li cycling li r3,1 to
 * li r10,1.
 *
 *   AM = addis 20,20,2; rlwinm 20,20,0,13,31      next M site
 *   AJ = addi 26,26,8192; rlwinm 26,26,0,17,31    next J site
 *   XM(op) = op, then AM         XJ(op) = op, then AJ
 *
 *   loop
 *   0  mfvscr; li; AM                      no store
 *   1  mfvscr; li; std r14 at M, AM        store misses
 *   2  mfvscr; li; std r14 at J, AJ        store hits
 *   3  mfvscr; li; stfd f14 at M, AM       store misses
 *   4  mfvscr; li; stfd f14 at J, AJ       store hits
 *   5  li; std r14 at M, AM; mffs
 *   6  li; std r14 at J, AJ; mffs
 *   7  li; stfd f14 at M, AM; mffs
 *   8  li; stfd f14 at J, AJ; mffs
 *   9  mfvscr; li; AJ                      no store
 *
 * Payload: big-endian u64 words. Loop i's smallest delta is word 2i and
 * its largest word 2i + 1.
 *   word
 *  28  the low 16 bits of the two buffers' addresses, ORed (0)
 *  29  REPS
 *  30  log2 of ITER
 *  31  0x50504453 ("PPDS"): the probe wrote every word
 */

#include <sys/process.h>
#include <sys/tty.h>

#include "cgov_lv2.h"
#include "cgov_ppu.h"
#include "cgov_out.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define LOOPS     14
#define WORDS     (2 * LOOPS + 4)
#define PAYLOAD   (WORDS * 8)
#define REPS      9
#define ITER_LOG2 14

#define M_BYTES   (512u * 1024u)
#define J_BYTES   (32u * 1024u)

static volatile unsigned char out[PAYLOAD] __attribute__((aligned(128)));

static unsigned char m_buf[M_BYTES] __attribute__((aligned(65536)));
static unsigned char j_buf[J_BYTES] __attribute__((aligned(65536)));
static unsigned char zero[128] __attribute__((aligned(128)));
static u64 m_off = 12u * 1024u;
static u64 j_off = 4u * 1024u;

#define EA(p) ((u64)(unsigned long)(const void *)(p))

CGOV_DEFINE_PUT(out)

/* Run `expr`, one timed loop, REPS times; keep the smallest delta in
 * word 2 * loop and the largest in the word after it. */
#define TIMED(loop, expr)                              \
    do {                                               \
        u64 lo_ = ~0ull, hi_ = 0;                      \
        unsigned r_;                                   \
        for (r_ = 0; r_ < REPS; r_++) {                \
            u64 t_ = (expr);                           \
            if (t_ < lo_)                              \
                lo_ = t_;                              \
            if (t_ > hi_)                              \
                hi_ = t_;                              \
        }                                              \
        put(2 * (loop), lo_);                          \
        put(2 * (loop) + 1, hi_);                      \
    } while (0)

#define LOOP_BEGIN "mtctr %[n]\n" ".p2align 5\n" "1:\n"
#define LOOP_END   "bdnz 1b\n"

#define D4   "li 3,1\n" "li 4,1\n" "li 5,1\n" "li 6,1\n"
#define D8   D4 "li 7,1\n" "li 8,1\n" "li 9,1\n" "li 10,1\n"
#define D16  D8 D8

#define MFVSCR "mfvscr 3\n"
#define MFFS   "mffs 0\n"
#define SYNC   "sync\n"
#define AM     "addis 20,20,2\n" "rlwinm 20,20,0,13,31\n"
#define AJ     "addi 26,26,8192\n" "rlwinm 26,26,0,17,31\n"
#define STD_M  "stdx 14,21,20\n" AM
#define STD_J  "stdx 14,23,26\n" AJ
#define STFD_M "stfdx 14,21,20\n" AM
#define STFD_J "stfdx 14,23,26\n" AJ

#define PROBE(name, body)                                               \
    static u64 __attribute__((noinline)) name(u64 n)                    \
    {                                                                   \
        register u64 mo __asm__("20") = m_off;                          \
        register u64 mb __asm__("21") = EA(m_buf);                      \
        register u64 jb __asm__("23") = EA(j_buf);                      \
        register u64 jo __asm__("26") = j_off;                          \
        u64 t0 = timebase();                                            \
        __asm__ volatile (                                              \
            LOOP_BEGIN body LOOP_END                                    \
            : "+r"(mo), "+r"(jo)                                        \
            : [n] "r"(n), "r"(mb), "r"(jb)                              \
            : "r3", "r4", "r5", "r6", "r7", "r8", "r9", "r10",          \
              "ctr", "memory", "fr0", "v3");                            \
        m_off = mo;                                                     \
        j_off = jo;                                                     \
        return timebase() - t0;                                         \
    }

PROBE(loop_none_m, MFVSCR D16 AM)
PROBE(loop_v_std_m, MFVSCR D16 STD_M)
PROBE(loop_v_std_j, MFVSCR D16 STD_J)
PROBE(loop_v_stfd_m, MFVSCR D16 STFD_M)
PROBE(loop_v_stfd_j, MFVSCR D16 STFD_J)
PROBE(loop_f_std_m, D16 STD_M MFFS)
PROBE(loop_f_std_j, D16 STD_J MFFS)
PROBE(loop_f_stfd_m, D16 STFD_M MFFS)
PROBE(loop_f_stfd_j, D16 STFD_J MFFS)
PROBE(loop_none_j, MFVSCR D16 AJ)
PROBE(loop_s_std_m, D16 STD_M SYNC)
PROBE(loop_s_std_j, D16 STD_J SYNC)
PROBE(loop_s_stfd_m, D16 STFD_M SYNC)
PROBE(loop_s_stfd_j, D16 STFD_J SYNC)

int main(void)
{
    unsigned i;
    const u64 n = 1ull << ITER_LOG2;

    for (i = 0; i < PAYLOAD; i++)
        out[i] = 0;
    for (i = 0; i < M_BYTES; i++)
        m_buf[i] = 0;
    for (i = 0; i < J_BYTES; i++)
        j_buf[i] = 0;
    for (i = 0; i < sizeof zero; i++)
        zero[i] = 0;
    /* r14 and f14 start zero. */
    __asm__ volatile (
        "lfd 14,0(%[p])\n" "li 14,0\n"
        : : [p] "b"(zero) : "fr14", "r14", "memory");

    TIMED(0, loop_none_m(n));
    TIMED(1, loop_v_std_m(n));
    TIMED(2, loop_v_std_j(n));
    TIMED(3, loop_v_stfd_m(n));
    TIMED(4, loop_v_stfd_j(n));
    TIMED(5, loop_f_std_m(n));
    TIMED(6, loop_f_std_j(n));
    TIMED(7, loop_f_stfd_m(n));
    TIMED(8, loop_f_stfd_j(n));
    TIMED(9, loop_none_j(n));
    TIMED(10, loop_s_std_m(n));
    TIMED(11, loop_s_std_j(n));
    TIMED(12, loop_s_stfd_m(n));
    TIMED(13, loop_s_stfd_j(n));

    put(2 * LOOPS, (EA(m_buf) | EA(j_buf)) & 0xFFFFull);
    put(2 * LOOPS + 1, REPS);
    put(2 * LOOPS + 2, ITER_LOG2);
    put(2 * LOOPS + 3, 0x50504453ull);

    cgov_write_frame(out, PAYLOAD);
    return 0;
}
