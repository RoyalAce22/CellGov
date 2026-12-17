/* PPU probe: what a dcbf of a line the L2 does not hold costs the barrier
 * after it, for each barrier, for the dcbfl form, for two such lines, and
 * when instructions that do not wait for the flush come between the dcbf
 * and the barrier.
 *
 * X is the first line of a 64 KB + 256-byte buffer the probe owns and
 * never writes; F = X + 0x8000 and F + 128 are the lines the loops flush.
 * No access reaches them, so the L2 holds neither. A loop is the flushes
 * of its case, G dependent `addi`, one barrier, and CHAIN dependent
 * `addi` that the barrier holds.
 *
 * Cases (each a loop of ITER iterations; G is the `addi` between):
 *   0  sync                          1  dcbf; sync
 *   2  dcbfl; sync                   3  dcbf; dcbf; sync
 *   4  lwsync                        5  dcbf; lwsync
 *   6  isync                         7  dcbf; isync
 *   8  G = 40; sync                  9  dcbf; G = 40; sync
 *  10  G = 100; sync                11  dcbf; G = 100; sync
 *
 * One untimed run of every case, then REPS repetitions, each one timed
 * run of every case in case order, between two time base reads.
 *
 * Payload (big-endian u32 words):
 *   0  REPS    1  ITER    2  CHAIN    3  X's low word
 *   4 + 2c, 5 + 2c  case c's smallest and largest time base ticks
 *  28  every loop counted its `addi` (1 = yes)
 *  29  0x50444D53 ("PDMS"): the probe ran every case
 * The probe makes no system call before its output, so no step can fail.
 */

#include <string.h>

#include <sys/process.h>
#include <sys/tty.h>

#include "cgov_lv2.h"
#include "cgov_out.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define WORDS  30
#define CASES  12
#define REPS   8
#define ITER   64
#define CHAIN  64
#define LINE   128u
#define FLUSH  0x8000u
#define BUF_BYTES (0x10000u + 2u * LINE)

static volatile unsigned int result[WORDS] __attribute__((aligned(128)));
static volatile unsigned char buf[BUF_BYTES] __attribute__((aligned(128)));

static inline unsigned long long sync_timebase(void)
{
    unsigned long long tb;
    __asm__ volatile ("sync\n\tmftb %0" : "=r"(tb) : : "memory");
    return tb;
}

#define STR2(x) #x
#define STR(x) STR2(x)

#define DCBF  "dcbf 0,%1\n\t"
#define NONE  ""

/* One loop: the flushes `pre`, g `addi`, `barrier`, CHAIN `addi`. */
#define LOOP(name, pre, g, barrier)                                     \
static unsigned int __attribute__((noinline))                           \
name(unsigned long f, unsigned long f2, unsigned long *n)               \
{                                                                       \
    unsigned long t = 0;                                                \
    unsigned long long t0 = sync_timebase();                            \
    __asm__ volatile ("mtctr %3\n"                                      \
                      ".p2align 5\n"                                    \
                      "1:\n\t"                                          \
                      pre                                               \
                      ".rept " STR(g) "\n\t"                            \
                      "addi %0,%0,1\n\t"                                \
                      ".endr\n\t"                                       \
                      barrier "\n\t"                                    \
                      ".rept " STR(CHAIN) "\n\t"                        \
                      "addi %0,%0,1\n\t"                                \
                      ".endr\n\t"                                       \
                      "bdnz 1b"                                         \
                      : "+b"(t)                                         \
                      : "r"(f), "r"(f2), "r"((unsigned long)ITER)       \
                      : "ctr", "memory");                               \
    t0 = sync_timebase() - t0;                                          \
    *n = t - (unsigned long)ITER * (g + CHAIN);                         \
    return (unsigned int)t0;                                            \
}

LOOP(c0, NONE, 0, "sync")
LOOP(c1, DCBF, 0, "sync")
LOOP(c2, "dcbfl 0,%1\n\t", 0, "sync")
LOOP(c3, DCBF "dcbf 0,%2\n\t", 0, "sync")
LOOP(c4, NONE, 0, "lwsync")
LOOP(c5, DCBF, 0, "lwsync")
LOOP(c6, NONE, 0, "isync")
LOOP(c7, DCBF, 0, "isync")
LOOP(c8, NONE, 40, "sync")
LOOP(c9, DCBF, 40, "sync")
LOOP(c10, NONE, 100, "sync")
LOOP(c11, DCBF, 100, "sync")

/* One run of case `c`. Clears `*ok` when a loop miscounts. */
static unsigned int run(unsigned int c, unsigned long x, unsigned int *ok)
{
    unsigned long f = x + FLUSH, f2 = f + LINE, n = 0;
    unsigned int ticks;
    switch (c) {
    case 0: ticks = c0(f, f2, &n); break;
    case 1: ticks = c1(f, f2, &n); break;
    case 2: ticks = c2(f, f2, &n); break;
    case 3: ticks = c3(f, f2, &n); break;
    case 4: ticks = c4(f, f2, &n); break;
    case 5: ticks = c5(f, f2, &n); break;
    case 6: ticks = c6(f, f2, &n); break;
    case 7: ticks = c7(f, f2, &n); break;
    case 8: ticks = c8(f, f2, &n); break;
    case 9: ticks = c9(f, f2, &n); break;
    case 10: ticks = c10(f, f2, &n); break;
    default: ticks = c11(f, f2, &n); break;
    }
    if (n != 0)
        *ok = 0;
    return ticks;
}

int main(void)
{
    unsigned int c, r, ok = 1;
    unsigned long x = (unsigned long)(const void *)buf;

    memset((void *)result, 0, sizeof(result));
    result[0] = REPS;
    result[1] = ITER;
    result[2] = CHAIN;
    result[3] = (unsigned int)x;

    for (c = 0; c < CASES; c++) {
        result[4 + 2 * c] = 0xFFFFFFFFu;
        run(c, x, &ok);
    }
    for (r = 0; r < REPS; r++) {
        for (c = 0; c < CASES; c++) {
            unsigned int t = run(c, x, &ok);
            if (t < result[4 + 2 * c])
                result[4 + 2 * c] = t;
            if (t > result[5 + 2 * c])
                result[5 + 2 * c] = t;
        }
    }
    result[28] = ok;
    result[29] = 0x50444D53u;
    cgov_write_frame(result, sizeof(result));
    return 0;
}
