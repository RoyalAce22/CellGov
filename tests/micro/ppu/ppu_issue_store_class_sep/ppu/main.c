/* PPU probe: whether the cost of the store misses behind a pair of
 * store misses in one L2 congruence class depends on what runs between
 * the flush's sync and the stores.
 *
 * The loops are those of ppu_issue_store_class_queue. X is the first
 * line of a 128 KB + 256-byte buffer. The L2 has 512 sets of 128-byte
 * lines, so lines 64 KB apart share one L2 congruence class:
 *   A  = X             A' = X + 0x10000  (A's class)
 *   B  = X + 0x80      B' = X + 0x10080  (B's class)
 * Each loop flushes the lines it stores to with dcbf and a sync, runs
 * SEP, stores the word already there, the value V, to each line in the
 * order below, runs one barrier and CHAIN dependent addi.
 *
 * Patterns:
 *   P  A, A'            a pair in one class
 *   Q  A, A', B         the pair, then a store to another class
 *   R  A, A', B, B'     the pair, then a pair in a second class
 *
 * SEP:
 *   0  nothing       1  one mftb       2  two mftb      3  four nops
 *
 * Case c = 8 * pattern + 2 * sep + barrier, barrier 0 lwsync, 1 sync.
 * Patterns P, Q, R are 0, 1, 2.
 *
 * One untimed run of every case, then REPS repetitions, each one timed
 * run of every case in case order, between two time base reads.
 *
 * Payload (big-endian u32 words):
 *   0  REPS    1  ITER    2  CHAIN    3  X's low word
 *   4 + 2c, 5 + 2c  case c's smallest and largest time base ticks
 *  52  every stored word is V after the runs (1 = yes)
 *  53  0x50535350 ("PSSP"): the probe wrote every word
 * The probe makes no system call before its output, so no step can fail.
 */

#include <string.h>

#include <sys/process.h>
#include <sys/tty.h>

#include "cgov_lv2.h"
#include "cgov_out.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define WORDS  54
#define CASES  24
#define REPS   8
#define ITER   64
#define CHAIN  256
#define V      0x53544F52u
#define LINE   128u
#define BUF_BYTES (0x20000u + 2u * LINE)
#define LINES  4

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

/* The flushes and the stores of the first two, three or four of the
 * lines %1 to %4. */
#define FLUSH2 "dcbf 0,%1\n\tdcbf 0,%2\n\t"
#define FLUSH3 FLUSH2 "dcbf 0,%3\n\t"
#define FLUSH4 FLUSH3 "dcbf 0,%4\n\t"
#define STORE2 "stw %5,0(%1)\n\tstw %5,0(%2)\n\t"
#define STORE3 STORE2 "stw %5,0(%3)\n\t"
#define STORE4 STORE3 "stw %5,0(%4)\n\t"

/* The separators. r11 takes the time base. */
#define SEP0 ""
#define SEP1 "mftb 11\n\t"
#define SEP2 "mftb 11\n\tmftb 11\n\t"
#define SEP3 "nop\n\tnop\n\tnop\n\tnop\n\t"

/* One loop: FLUSH, a sync, SEP, STORE, BARRIER and the chain. */
#define STORE_LOOP(name, flush, sep, store, barrier)                    \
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
                      sep                                               \
                      store                                             \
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

#define LOOPS_OF(n, flush, store)                                       \
    STORE_LOOP(n##_0_lwsync, flush, SEP0, store, "lwsync")              \
    STORE_LOOP(n##_0_sync, flush, SEP0, store, "sync")                  \
    STORE_LOOP(n##_1_lwsync, flush, SEP1, store, "lwsync")              \
    STORE_LOOP(n##_1_sync, flush, SEP1, store, "sync")                  \
    STORE_LOOP(n##_2_lwsync, flush, SEP2, store, "lwsync")              \
    STORE_LOOP(n##_2_sync, flush, SEP2, store, "sync")                  \
    STORE_LOOP(n##_3_lwsync, flush, SEP3, store, "lwsync")              \
    STORE_LOOP(n##_3_sync, flush, SEP3, store, "sync")

LOOPS_OF(two, FLUSH2, STORE2)
LOOPS_OF(three, FLUSH3, STORE3)
LOOPS_OF(four, FLUSH4, STORE4)

typedef unsigned int (*loop_fn)(const unsigned long *, unsigned long);

static const loop_fn loops[CASES] = {
    two_0_lwsync, two_0_sync, two_1_lwsync, two_1_sync,
    two_2_lwsync, two_2_sync, two_3_lwsync, two_3_sync,
    three_0_lwsync, three_0_sync, three_1_lwsync, three_1_sync,
    three_2_lwsync, three_2_sync, three_3_lwsync, three_3_sync,
    four_0_lwsync, four_0_sync, four_1_lwsync, four_1_sync,
    four_2_lwsync, four_2_sync, four_3_lwsync, four_3_sync,
};

/* The offsets from X of every line a case stores to. */
static const unsigned long offsets[] = { 0, 0x80, 0x10000, 0x10080 };
#define OFFSETS (sizeof(offsets) / sizeof(offsets[0]))

int main(void)
{
    unsigned int c, r, i, held = 1;
    unsigned long x = (unsigned long)(const void *)buf;
    const unsigned long pair[LINES] = { x, x + 0x10000, x + 0x80, x + 0x10080 };

    memset((void *)result, 0, sizeof(result));
    result[0] = REPS;
    result[1] = ITER;
    result[2] = CHAIN;
    result[3] = (unsigned int)x;

    /* Every word a store writes holds V already. */
    for (i = 0; i < OFFSETS; i++)
        *(volatile unsigned int *)(x + offsets[i]) = V;
    __sync_synchronize();

    for (c = 0; c < CASES; c++) {
        result[4 + 2 * c] = 0xFFFFFFFFu;
        loops[c](pair, V);
    }
    for (r = 0; r < REPS; r++) {
        for (c = 0; c < CASES; c++) {
            unsigned int t = loops[c](pair, V);
            if (t < result[4 + 2 * c])
                result[4 + 2 * c] = t;
            if (t > result[5 + 2 * c])
                result[5 + 2 * c] = t;
        }
    }
    for (i = 0; i < OFFSETS; i++)
        held &= *(volatile unsigned int *)(x + offsets[i]) == V;
    result[52] = held;
    result[53] = 0x50535350u;
    cgov_write_frame(result, sizeof(result));
    return 0;
}
