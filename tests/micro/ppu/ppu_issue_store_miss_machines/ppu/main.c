/* PPU probe: how long a sync waits after a run of stores to lines the
 * caches do not hold, and whether two stores to lines of one L2
 * congruence class wait longer than two stores to lines of two classes.
 *
 * X is the first line of a 128 KB + 256-byte buffer the probe owns. A
 * run of n stores is `stw v,0(x + 128 i)` for i below n, to n
 * consecutive lines. A pair is `stw v,0(x)` and `stw v,0(y)`: with y =
 * x + 0x10000 the two lines are 64 KB apart, the stride of the L2's 512
 * sets of 128-byte lines, so they share one congruence class; with y =
 * x + 0x10080 they are in two classes. Each store writes the word
 * already there, the value V. Before the stores, every line they write
 * is flushed with `dcbf` and a `sync`, so each store finds its line
 * missing. After the barrier, CHAIN dependent `addi` take longer than a
 * line's trip from memory, so a barrier that does not wait for the
 * lines lets the chain run under the fetches.
 *
 * Cases (each a loop of ITER iterations):
 *   0  run of 1;  lwsync        1  run of 1;  sync
 *   2  run of 6;  lwsync        3  run of 6;  sync
 *   4  run of 7;  lwsync        5  run of 7;  sync
 *   6  run of 12; lwsync        7  run of 12; sync
 *   8  run of 13; lwsync        9  run of 13; sync
 *  10  pair, one class; sync   11  pair, two classes; sync
 *  12  pair, one class; lwsync 13  pair, two classes; lwsync
 *
 * One untimed run of every case, then REPS repetitions, each one timed
 * run of every case in case order, between two time base reads.
 *
 * Payload (big-endian u32 words):
 *   0  REPS    1  ITER    2  CHAIN    3  X's low word
 *   4 + 2c, 5 + 2c  case c's smallest and largest time base ticks
 *  32  every stored word is V after the runs (1 = yes)
 *  33  0x50534D4D ("PSMM"): the probe wrote every word
 * The probe makes no system call before its output, so no step can fail.
 */

#include <string.h>

#include <sys/process.h>
#include <sys/tty.h>

#include "cgov_lv2.h"
#include "cgov_out.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define WORDS  34
#define CASES  14
#define REPS   8
#define ITER   64
#define CHAIN  256
#define V      0x53544F52u
#define LINE   128u
#define BUF_BYTES (0x20000u + 2u * LINE)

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

/* One run loop: flush n lines from x, then n stores, BARRIER and the
 * chain. */
#define RUN_LOOP(name, n, barrier)                                      \
static unsigned int __attribute__((noinline))                           \
name(unsigned long x, unsigned long y, unsigned long v)                 \
{                                                                       \
    unsigned long t = 0, p;                                             \
    unsigned long long t0 = sync_timebase();                            \
    (void)y;                                                            \
    __asm__ volatile ("mtctr %4\n"                                      \
                      ".p2align 5\n"                                    \
                      "1:\n\t"                                          \
                      "mr %2,%1\n\t"                                    \
                      ".rept " STR(n) "\n\t"                            \
                      "dcbf 0,%2\n\t"                                   \
                      "addi %2,%2,128\n\t"                              \
                      ".endr\n\t"                                       \
                      "sync\n\t"                                        \
                      ".set cgov_i,0\n\t"                               \
                      ".rept " STR(n) "\n\t"                            \
                      "stw %3,cgov_i*128(%1)\n\t"                       \
                      ".set cgov_i,cgov_i+1\n\t"                        \
                      ".endr\n\t"                                       \
                      barrier "\n\t"                                    \
                      ".rept " STR(CHAIN) "\n\t"                        \
                      "addi %0,%0,1\n\t"                                \
                      ".endr\n\t"                                       \
                      "bdnz 1b"                                         \
                      : "+b"(t), "+b"(x), "=&b"(p)                      \
                      : "r"(v), "r"((unsigned long)ITER)                \
                      : "ctr", "memory");                               \
    t0 = sync_timebase() - t0;                                          \
    sink += t;                                                          \
    return (unsigned int)t0;                                            \
}

/* One pair loop: flush the lines at x and y, then a store to each,
 * BARRIER and the chain. */
#define PAIR_LOOP(name, barrier)                                        \
static unsigned int __attribute__((noinline))                           \
name(unsigned long x, unsigned long y, unsigned long v)                 \
{                                                                       \
    unsigned long t = 0;                                                \
    unsigned long long t0 = sync_timebase();                            \
    __asm__ volatile ("mtctr %4\n"                                      \
                      ".p2align 5\n"                                    \
                      "1:\n\t"                                          \
                      "dcbf 0,%1\n\t"                                   \
                      "dcbf 0,%2\n\t"                                   \
                      "sync\n\t"                                        \
                      "stw %3,0(%1)\n\t"                                \
                      "stw %3,0(%2)\n\t"                                \
                      barrier "\n\t"                                    \
                      ".rept " STR(CHAIN) "\n\t"                        \
                      "addi %0,%0,1\n\t"                                \
                      ".endr\n\t"                                       \
                      "bdnz 1b"                                         \
                      : "+b"(t)                                         \
                      : "b"(x), "b"(y), "r"(v), "r"((unsigned long)ITER) \
                      : "ctr", "memory");                               \
    t0 = sync_timebase() - t0;                                          \
    sink += t;                                                          \
    return (unsigned int)t0;                                            \
}

RUN_LOOP(run1_lwsync, 1, "lwsync")
RUN_LOOP(run1_sync, 1, "sync")
RUN_LOOP(run6_lwsync, 6, "lwsync")
RUN_LOOP(run6_sync, 6, "sync")
RUN_LOOP(run7_lwsync, 7, "lwsync")
RUN_LOOP(run7_sync, 7, "sync")
RUN_LOOP(run12_lwsync, 12, "lwsync")
RUN_LOOP(run12_sync, 12, "sync")
RUN_LOOP(run13_lwsync, 13, "lwsync")
RUN_LOOP(run13_sync, 13, "sync")
PAIR_LOOP(pair_sync, "sync")
PAIR_LOOP(pair_lwsync, "lwsync")

static unsigned int run(unsigned int c, unsigned long x)
{
    unsigned long same = x + 0x10000, other = x + 0x10080;
    switch (c) {
    case 0: return run1_lwsync(x, 0, V);
    case 1: return run1_sync(x, 0, V);
    case 2: return run6_lwsync(x, 0, V);
    case 3: return run6_sync(x, 0, V);
    case 4: return run7_lwsync(x, 0, V);
    case 5: return run7_sync(x, 0, V);
    case 6: return run12_lwsync(x, 0, V);
    case 7: return run12_sync(x, 0, V);
    case 8: return run13_lwsync(x, 0, V);
    case 9: return run13_sync(x, 0, V);
    case 10: return pair_sync(x, same, V);
    case 11: return pair_sync(x, other, V);
    case 12: return pair_lwsync(x, same, V);
    default: return pair_lwsync(x, other, V);
    }
}

int main(void)
{
    unsigned int c, r, i, held = 1;
    unsigned long x = (unsigned long)(const void *)buf;
    volatile unsigned int *w;

    memset((void *)result, 0, sizeof(result));
    result[0] = REPS;
    result[1] = ITER;
    result[2] = CHAIN;
    result[3] = (unsigned int)x;

    /* Every word a store writes holds V already. */
    for (i = 0; i < 13; i++)
        *(volatile unsigned int *)(x + i * LINE) = V;
    *(volatile unsigned int *)(x + 0x10000) = V;
    *(volatile unsigned int *)(x + 0x10080) = V;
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
    for (i = 0; i < 13; i++) {
        w = (volatile unsigned int *)(x + i * LINE);
        held &= *w == V;
    }
    held &= *(volatile unsigned int *)(x + 0x10000) == V;
    held &= *(volatile unsigned int *)(x + 0x10080) == V;
    result[32] = held;
    result[33] = 0x50534D4Du;
    cgov_write_frame(result, sizeof(result));
    return 0;
}
