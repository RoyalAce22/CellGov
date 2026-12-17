/* PPU probe: what a run of stores to lines the L2 holds costs as the
 * run grows from one line past six, with the dcbf of the same count of
 * lines the stores do not write. It is the control of
 * ppu_issue_store_miss_machines, whose loops flush the stored lines.
 *
 * X is the first line of a 64 KB + 256-byte buffer the probe owns; F =
 * X + 0x8000 is the first of the lines the loops flush. A run of n is
 * `dcbf` of n consecutive lines from F, a `sync`, `stw v,0(x + 128 i)`
 * for i below n, one barrier and CHAIN dependent `addi`. Each store
 * writes the word already there, the value V. The stored lines are
 * never flushed, so each store finds its line in the L2.
 *
 * Cases (each a loop of ITER iterations):
 *   0  run of 1;  lwsync        1  run of 1;  sync
 *   2  run of 6;  lwsync        3  run of 6;  sync
 *   4  run of 7;  lwsync        5  run of 7;  sync
 *   6  run of 12; lwsync        7  run of 12; sync
 *   8  run of 13; lwsync        9  run of 13; sync
 *
 * One untimed run of every case, then REPS repetitions, each one timed
 * run of every case in case order, between two time base reads.
 *
 * Payload (big-endian u32 words):
 *   0  REPS    1  ITER    2  CHAIN    3  X's low word
 *   4 + 2c, 5 + 2c  case c's smallest and largest time base ticks
 *  24  every stored word is V after the runs (1 = yes)
 *  25  0x50534D48 ("PSMH"): the probe wrote every word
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

/* One run loop: flush n lines from f, then n stores from x, BARRIER and
 * the chain. */
#define RUN_LOOP(name, n, barrier)                                      \
static unsigned int __attribute__((noinline))                           \
name(unsigned long x, unsigned long f, unsigned long v)                 \
{                                                                       \
    unsigned long t = 0, p;                                             \
    unsigned long long t0 = sync_timebase();                            \
    __asm__ volatile ("mtctr %5\n"                                      \
                      ".p2align 5\n"                                    \
                      "1:\n\t"                                          \
                      "mr %2,%3\n\t"                                    \
                      ".rept " STR(n) "\n\t"                            \
                      "dcbf 0,%2\n\t"                                   \
                      "addi %2,%2,128\n\t"                              \
                      ".endr\n\t"                                       \
                      "sync\n\t"                                        \
                      ".set cgov_i,0\n\t"                               \
                      ".rept " STR(n) "\n\t"                            \
                      "stw %4,cgov_i*128(%1)\n\t"                       \
                      ".set cgov_i,cgov_i+1\n\t"                        \
                      ".endr\n\t"                                       \
                      barrier "\n\t"                                    \
                      ".rept " STR(CHAIN) "\n\t"                        \
                      "addi %0,%0,1\n\t"                                \
                      ".endr\n\t"                                       \
                      "bdnz 1b"                                         \
                      : "+b"(t), "+b"(x), "=&b"(p)                      \
                      : "b"(f), "r"(v), "r"((unsigned long)ITER)        \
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

static unsigned int run(unsigned int c, unsigned long x)
{
    unsigned long f = x + FLUSH;
    switch (c) {
    case 0: return run1_lwsync(x, f, V);
    case 1: return run1_sync(x, f, V);
    case 2: return run6_lwsync(x, f, V);
    case 3: return run6_sync(x, f, V);
    case 4: return run7_lwsync(x, f, V);
    case 5: return run7_sync(x, f, V);
    case 6: return run12_lwsync(x, f, V);
    case 7: return run12_sync(x, f, V);
    case 8: return run13_lwsync(x, f, V);
    default: return run13_sync(x, f, V);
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
    result[25] = 0x50534D48u;
    cgov_write_frame(result, sizeof(result));
    return 0;
}
