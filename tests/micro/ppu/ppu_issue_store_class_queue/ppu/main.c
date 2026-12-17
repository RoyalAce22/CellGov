/* PPU probe: whether a store miss that waits in the L2 store queue for
 * another store's read-and-claim machine on its congruence class holds
 * the store misses queued behind it.
 *
 * X is the first line of a 128 KB + 256-byte buffer the probe owns. The
 * L2 has 512 sets of 128-byte lines, so lines 64 KB apart share one L2
 * congruence class:
 *   A  = X             A' = X + 0x10000  (A's class)
 *   B  = X + 0x80      B' = X + 0x10080  (B's class)
 *   C  = X + 0x100     D  = X + 0x180
 * Each loop flushes the lines it stores to with `dcbf` and a `sync`, so
 * each store finds its line missing, then stores the word already there,
 * the value V, to each line in the order below. After the barrier, CHAIN
 * dependent `addi` take longer than a line's trip from memory, so a
 * barrier that does not wait for the lines lets the chain run under the
 * fetches.
 *
 * Stores of each pattern:
 *   P  A, A'            a pair in one class
 *   Q  A, A', B         the pair, then a store to another class
 *   R  A, A', B, B'     the pair, then a pair in a second class
 *   S  A, B, C, D       four stores to four classes
 *
 * Cases (each a loop of ITER iterations):
 *   0  P; lwsync    1  P; sync
 *   2  Q; lwsync    3  Q; sync
 *   4  R; lwsync    5  R; sync
 *   6  S; lwsync    7  S; sync
 *
 * One untimed run of every case, then REPS repetitions, each one timed
 * run of every case in case order, between two time base reads.
 *
 * Payload (big-endian u32 words):
 *   0  REPS    1  ITER    2  CHAIN    3  X's low word
 *   4 + 2c, 5 + 2c  case c's smallest and largest time base ticks
 *  20  every stored word is V after the runs (1 = yes)
 *  21  0x50534351 ("PSCQ"): the probe wrote every word
 * The probe makes no system call before its output, so no step can fail.
 */

#include <string.h>

#include <sys/process.h>
#include <sys/tty.h>

#include "cgov_lv2.h"
#include "cgov_out.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define WORDS  22
#define CASES  8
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

/* One loop: FLUSH, a sync, STORE, BARRIER and the chain. */
#define STORE_LOOP(name, flush, store, barrier)                         \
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
                      store                                             \
                      barrier "\n\t"                                    \
                      ".rept " STR(CHAIN) "\n\t"                        \
                      "addi %0,%0,1\n\t"                                \
                      ".endr\n\t"                                       \
                      "bdnz 1b"                                         \
                      : "+b"(t)                                         \
                      : "b"(l[0]), "b"(l[1]), "b"(l[2]), "b"(l[3]),     \
                        "r"(v), "r"((unsigned long)ITER)                \
                      : "ctr", "memory");                               \
    t0 = sync_timebase() - t0;                                          \
    sink += t;                                                          \
    return (unsigned int)t0;                                            \
}

STORE_LOOP(two_lwsync, FLUSH2, STORE2, "lwsync")
STORE_LOOP(two_sync, FLUSH2, STORE2, "sync")
STORE_LOOP(three_lwsync, FLUSH3, STORE3, "lwsync")
STORE_LOOP(three_sync, FLUSH3, STORE3, "sync")
STORE_LOOP(four_lwsync, FLUSH4, STORE4, "lwsync")
STORE_LOOP(four_sync, FLUSH4, STORE4, "sync")

static unsigned int run(unsigned int c, unsigned long x)
{
    /* The lines of each pattern, in store order. */
    const unsigned long pair[LINES] = { x, x + 0x10000, x + 0x80, x + 0x10080 };
    const unsigned long four[LINES] = { x, x + 0x80, x + 0x100, x + 0x180 };
    switch (c) {
    case 0: return two_lwsync(pair, V);
    case 1: return two_sync(pair, V);
    case 2: return three_lwsync(pair, V);
    case 3: return three_sync(pair, V);
    case 4: return four_lwsync(pair, V);
    case 5: return four_sync(pair, V);
    case 6: return four_lwsync(four, V);
    default: return four_sync(four, V);
    }
}

/* The offsets from X of every line a case stores to. */
static const unsigned long offsets[] = {
    0, 0x80, 0x100, 0x180, 0x10000, 0x10080,
};
#define OFFSETS (sizeof(offsets) / sizeof(offsets[0]))

int main(void)
{
    unsigned int c, r, i, held = 1;
    unsigned long x = (unsigned long)(const void *)buf;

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
        run(c, x);
    }
    for (r = 0; r < REPS; r++) {
        for (c = 0; c < CASES; c++) {
            unsigned int t = run(c, x);
            if (t < result[4 + 2 * c])
                result[4 + 2 * c] = t;
            if (t > result[5 + 2 * c])
                result[5 + 2 * c] = t;
        }
    }
    for (i = 0; i < OFFSETS; i++)
        held &= *(volatile unsigned int *)(x + offsets[i]) == V;
    result[20] = held;
    result[21] = 0x50534351u;
    cgov_write_frame(result, sizeof(result));
    return 0;
}
