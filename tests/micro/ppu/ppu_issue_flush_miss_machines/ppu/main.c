/* PPU probe: whether a store to a line the L2 does not hold waits for
 * the `dcbf` of a line the L2 does not hold that comes before it, with
 * no `sync` between the two.
 *
 * X is the first line of a 64 KB + 256-byte buffer the probe owns; F =
 * X + 0x8000 is the first of a run of lines no loop writes. A loop is:
 *   1. `dcbf` of n consecutive lines from X, the lines the stores
 *      write, then a `sync`: each store finds its line missing;
 *   2. `dcbf` of n consecutive lines from G, lines the L2 does not hold
 *      (the lines at F, or the lines at X again, which step 1 flushed);
 *   3. a `sync` or nothing, as the case says;
 *   4. `stw v,0(x + 128 i)` for i below n;
 *   5. a `sync`, then CHAIN dependent `addi`.
 * Each store writes the word already there, the value V. With G = F the
 * flushed lines and the stored lines are in different L2 congruence
 * classes. With G = X each store follows the `dcbf` of its own line, so
 * the two share a class.
 *
 * Cases (each a loop of ITER iterations):
 *   0  n 1; G = F; no sync before the stores
 *   1  n 6; G = F; no sync before the stores
 *   2  n 7; G = F; no sync before the stores
 *   3  n 1; G = X; no sync before the stores
 *   4  n 6; G = X; no sync before the stores
 *   5  n 1; G = F; a sync before the stores
 *   6  n 6; G = F; a sync before the stores
 *   7  n 7; G = F; a sync before the stores
 *   8  n 1; G = X; a sync before the stores
 *   9  n 6; G = X; a sync before the stores
 *
 * One untimed run of every case, then REPS repetitions, each one timed
 * run of every case in case order, between two time base reads.
 *
 * Payload (big-endian u32 words):
 *   0  REPS    1  ITER    2  CHAIN    3  X's low word
 *   4 + 2c, 5 + 2c  case c's smallest and largest time base ticks
 *  24  every stored word is V after the runs (1 = yes)
 *  25  0x50464D4D ("PFMM"): the probe wrote every word
 * The probe makes no system call before its output, so no step can fail.
 */

#include <string.h>

#include <sys/process.h>
#include <sys/tty.h>

#include "cgov_lv2.h"
#include "cgov_out.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define WORDS  26
#define CASES  10
#define REPS   8
#define ITER   64
#define CHAIN  256
#define V      0x53544F52u
#define LINE   128u
#define FLUSH  0x8000u
#define BUF_BYTES (0x10000u + 2u * LINE)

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

/* One loop: flush n lines from x and `sync`, flush n lines from g, MID
 * (a `sync` or nothing), n stores from x, a `sync` and the chain. */
#define RUN_LOOP(name, n, mid)                                          \
static unsigned int __attribute__((noinline))                           \
name(unsigned long x, unsigned long g, unsigned long v)                 \
{                                                                       \
    unsigned long t = 0, p;                                             \
    unsigned long long t0 = sync_timebase();                            \
    __asm__ volatile ("mtctr %5\n"                                      \
                      ".p2align 5\n"                                    \
                      "1:\n\t"                                          \
                      "mr %2,%1\n\t"                                    \
                      ".rept " STR(n) "\n\t"                            \
                      "dcbf 0,%2\n\t"                                   \
                      "addi %2,%2,128\n\t"                              \
                      ".endr\n\t"                                       \
                      "sync\n\t"                                        \
                      "mr %2,%3\n\t"                                    \
                      ".rept " STR(n) "\n\t"                            \
                      "dcbf 0,%2\n\t"                                   \
                      "addi %2,%2,128\n\t"                              \
                      ".endr\n\t"                                       \
                      mid "\n\t"                                        \
                      ".set cgov_i,0\n\t"                               \
                      ".rept " STR(n) "\n\t"                            \
                      "stw %4,cgov_i*128(%1)\n\t"                       \
                      ".set cgov_i,cgov_i+1\n\t"                        \
                      ".endr\n\t"                                       \
                      "sync\n\t"                                        \
                      ".rept " STR(CHAIN) "\n\t"                        \
                      "addi %0,%0,1\n\t"                                \
                      ".endr\n\t"                                       \
                      "bdnz 1b"                                         \
                      : "+b"(t), "+b"(x), "=&b"(p)                      \
                      : "b"(g), "r"(v), "r"((unsigned long)ITER)        \
                      : "ctr", "memory");                               \
    t0 = sync_timebase() - t0;                                          \
    sink += t;                                                          \
    return (unsigned int)t0;                                            \
}

RUN_LOOP(run1_other, 1, "")
RUN_LOOP(run6_other, 6, "")
RUN_LOOP(run7_other, 7, "")
RUN_LOOP(run1_same, 1, "")
RUN_LOOP(run6_same, 6, "")
RUN_LOOP(run1_other_sync, 1, "sync")
RUN_LOOP(run6_other_sync, 6, "sync")
RUN_LOOP(run7_other_sync, 7, "sync")
RUN_LOOP(run1_same_sync, 1, "sync")
RUN_LOOP(run6_same_sync, 6, "sync")

static unsigned int run(unsigned int c, unsigned long x)
{
    unsigned long f = x + FLUSH;
    switch (c) {
    case 0: return run1_other(x, f, V);
    case 1: return run6_other(x, f, V);
    case 2: return run7_other(x, f, V);
    case 3: return run1_same(x, x, V);
    case 4: return run6_same(x, x, V);
    case 5: return run1_other_sync(x, f, V);
    case 6: return run6_other_sync(x, f, V);
    case 7: return run7_other_sync(x, f, V);
    case 8: return run1_same_sync(x, x, V);
    default: return run6_same_sync(x, x, V);
    }
}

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
    for (i = 0; i < 13; i++)
        *(volatile unsigned int *)(x + i * LINE) = V;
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
    for (i = 0; i < 13; i++)
        held &= *(volatile unsigned int *)(x + i * LINE) == V;
    result[24] = held;
    result[25] = 0x50464D4Du;
    cgov_write_frame(result, sizeof(result));
    return 0;
}
