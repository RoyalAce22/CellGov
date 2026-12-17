/* PPU probe: why the loop that flushes a pair of lines of one L2
 * congruence class, syncs and stores to them at once runs faster than
 * the same loop with any instruction before the stores or a third
 * flushed line.
 *
 * X is the first line of the probe's buffer. The L2 has 512 sets of
 * 128-byte lines, so lines 64 KB apart share one L2 congruence class:
 *   A  = X     A' = X + 0x10000   (class a)
 *   B  = X + 0x80                  (class a + 1)
 *   N  = X + 0x200                 (class a + 4), never flushed
 * Each loop runs its flushes, a sync, PRE, its stores, POST, one barrier
 * and CHAIN dependent addi. Each stw writes the word already there, the
 * value V.
 *
 *   shape  flushes      PRE                   stores      POST
 *   0      A, A'        -                     A, A'       -
 *   1      A, A'        -                     A, A'       4 nops
 *   2      A, A'        -                     A, A', N    -
 *   3      A, B, A'     -                     A, A', B    -
 *   4      A, A', B     -                     A, A', B    -
 *   5      A, A'        1 nop                 A, A'       -
 *   6      A, A'        2 nops                A, A'       -
 *   7      A, A'        3 nops                A, A'       -
 *   8-14   A, A'        32, 64, 96, 128, 160, A, A'       -
 *                       192, 256 dependent
 *                       addi
 *
 * Case c = 2 * shape + barrier, barrier 0 lwsync, 1 sync.
 *
 * One untimed run of every case, then REPS repetitions, each one timed
 * run of every case in case order, between two time base reads.
 *
 * Payload (big-endian u32 words):
 *   0  REPS    1  ITER    2  CHAIN    3  X's low word
 *   4 + 2c, 5 + 2c  case c's smallest and largest time base ticks
 *  64  every stored word is V after the runs (1 = yes)
 *  65  0x50534352 ("PSCR"): the probe wrote every word
 * The probe makes no system call before its output, so no step can fail.
 */

#include <string.h>

#include <sys/process.h>
#include <sys/tty.h>

#include "cgov_lv2.h"
#include "cgov_out.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define WORDS  66
#define CASES  30
#define REPS   8
#define ITER   64
#define CHAIN  256
#define V      0x53544F52u
#define BUF_BYTES (0x10000u + 0x100u)

static volatile unsigned int result[WORDS] __attribute__((aligned(128)));
static volatile unsigned char buf[BUF_BYTES] __attribute__((aligned(128)));
static volatile unsigned long sink;

static inline unsigned long long sync_timebase(void)
{
    unsigned long long tb;
    __asm__ volatile ("sync\n\tmftb %0" : "=r"(tb) : : "memory");
    return tb;
}

#define STR2(x) #x
#define STR(x) STR2(x)

/* The lines: A in %1, A' in %2, B in %3, N in %4; V in %5. */
#define F_P   "dcbf 0,%1\n\tdcbf 0,%2\n\t"
#define F_ABA "dcbf 0,%1\n\tdcbf 0,%3\n\tdcbf 0,%2\n\t"
#define F_AAB "dcbf 0,%1\n\tdcbf 0,%2\n\tdcbf 0,%3\n\t"
#define S_P   "stw %5,0(%1)\n\tstw %5,0(%2)\n\t"
#define S_PN  S_P "stw %5,0(%4)\n\t"
#define S_PB  S_P "stw %5,0(%3)\n\t"
#define NOPS(n) ".rept " #n "\n\tnop\n\t.endr\n\t"
/* n dependent addi on r11. */
#define ADDIS(n) "li 11,0\n\t.rept " #n "\n\taddi 11,11,1\n\t.endr\n\t"

/* One loop: FLUSH, a sync, PRE, STORE, POST, BARRIER and the chain. */
#define LOOP(name, flush, pre, store, post, barrier)                    \
static unsigned int __attribute__((noinline))                           \
name(const unsigned long *l, unsigned long v)                           \
{                                                                       \
    unsigned long t = 0;                                                \
    unsigned long long t0 = sync_timebase();                            \
    __asm__ volatile ("mtctr %6\n"                                      \
                      ".p2align 5\n"                                    \
                      "1:\n\t"                                          \
                      flush                                             \
                      "sync\n\t"                                        \
                      pre                                               \
                      store                                             \
                      post                                              \
                      barrier "\n\t"                                    \
                      ".rept " STR(CHAIN) "\n\t"                        \
                      "addi %0,%0,1\n\t"                                \
                      ".endr\n\t"                                       \
                      "bdnz 1b"                                         \
                      : "+b"(t)                                         \
                      : "b"(l[0]), "b"(l[1]), "b"(l[2]), "b"(l[3]),     \
                        "r"(v), "r"((unsigned long)ITER)                \
                      : "ctr", "r11", "memory");                        \
    t0 = sync_timebase() - t0;                                          \
    sink += t;                                                          \
    return (unsigned int)t0;                                            \
}

#define BOTH(n, flush, pre, store, post)                                \
    LOOP(n##_lwsync, flush, pre, store, post, "lwsync")                 \
    LOOP(n##_sync, flush, pre, store, post, "sync")

BOTH(s0, F_P, "", S_P, "")
BOTH(s1, F_P, "", S_P, NOPS(4))
BOTH(s2, F_P, "", S_PN, "")
BOTH(s3, F_ABA, "", S_PB, "")
BOTH(s4, F_AAB, "", S_PB, "")
BOTH(s5, F_P, NOPS(1), S_P, "")
BOTH(s6, F_P, NOPS(2), S_P, "")
BOTH(s7, F_P, NOPS(3), S_P, "")
BOTH(s8, F_P, ADDIS(32), S_P, "")
BOTH(s9, F_P, ADDIS(64), S_P, "")
BOTH(s10, F_P, ADDIS(96), S_P, "")
BOTH(s11, F_P, ADDIS(128), S_P, "")
BOTH(s12, F_P, ADDIS(160), S_P, "")
BOTH(s13, F_P, ADDIS(192), S_P, "")
BOTH(s14, F_P, ADDIS(256), S_P, "")

typedef unsigned int (*loop_fn)(const unsigned long *, unsigned long);

#define PAIR_OF(n) n##_lwsync, n##_sync
static const loop_fn loops[CASES] = {
    PAIR_OF(s0), PAIR_OF(s1), PAIR_OF(s2), PAIR_OF(s3), PAIR_OF(s4),
    PAIR_OF(s5), PAIR_OF(s6), PAIR_OF(s7), PAIR_OF(s8), PAIR_OF(s9),
    PAIR_OF(s10), PAIR_OF(s11), PAIR_OF(s12), PAIR_OF(s13), PAIR_OF(s14),
};

/* The offsets from X of every line a case stores to. */
static const unsigned long offsets[] = { 0, 0x80, 0x200, 0x10000 };
#define OFFSETS (sizeof(offsets) / sizeof(offsets[0]))

int main(void)
{
    unsigned int c, r, i, held = 1;
    unsigned long x = (unsigned long)(const void *)buf;
    const unsigned long lines[4] = { x, x + 0x10000, x + 0x80, x + 0x200 };

    memset((void *)result, 0, sizeof(result));
    result[0] = REPS;
    result[1] = ITER;
    result[2] = CHAIN;
    result[3] = (unsigned int)x;

    for (i = 0; i < OFFSETS; i++)
        *(volatile unsigned int *)(x + offsets[i]) = V;
    __sync_synchronize();

    for (c = 0; c < CASES; c++) {
        result[4 + 2 * c] = 0xFFFFFFFFu;
        loops[c](lines, V);
    }
    for (r = 0; r < REPS; r++) {
        for (c = 0; c < CASES; c++) {
            unsigned int t = loops[c](lines, V);
            if (t < result[4 + 2 * c])
                result[4 + 2 * c] = t;
            if (t > result[5 + 2 * c])
                result[5 + 2 * c] = t;
        }
    }
    for (i = 0; i < OFFSETS; i++)
        held &= *(volatile unsigned int *)(x + offsets[i]) == V;
    result[64] = held;
    result[65] = 0x50534352u;
    cgov_write_frame(result, sizeof(result));
    return 0;
}
