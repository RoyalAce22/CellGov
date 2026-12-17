/* PPU probe: which barrier between a flush and the stores makes a pair of
 * store misses in one L2 congruence class wait for its class.
 *
 * X is the first line of the probe's buffer. The L2 has 512 sets of
 * 128-byte lines, so lines 64 KB apart share one L2 congruence class:
 *   A  = X     A' = X + 0x10000   (class a)
 *   B  = X + 0x80                  (class a + 1)
 * Each loop flushes A, A' and B with dcbf, runs its barrier, stores to A,
 * A' and B, runs one lwsync and CHAIN dependent addi. Each stw writes the
 * word already there, the value V, so every flushed line is modified.
 *
 *   case  barrier
 *   0     sync
 *   1     lwsync
 *   2     eieio
 *   3     none
 *
 * One untimed run of every case, then REPS repetitions, each one timed
 * run of every case in case order, between two time base reads.
 *
 * Payload (big-endian u32 words):
 *   0  REPS    1  ITER    2  CHAIN    3  X's low word
 *   4 + 2c, 5 + 2c  case c's smallest and largest time base ticks
 *  12  every stored word is V after the runs (1 = yes)
 *  13  0x5053424B ("PSBK"): the probe wrote every word
 * The probe makes no system call before its output, so no step can fail.
 */

#include <string.h>

#include <sys/process.h>
#include <sys/tty.h>

#include "cgov_lv2.h"
#include "cgov_out.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define WORDS  14
#define CASES  4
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

/* The lines: A %1, A' %2, B %3; V %4. */
#define FLUSH "dcbf 0,%1\n\tdcbf 0,%2\n\tdcbf 0,%3\n\t"
#define STORE "stw %4,0(%1)\n\tstw %4,0(%2)\n\tstw %4,0(%3)\n\t"

#define LOOP(name, barrier)                                             \
static unsigned int __attribute__((noinline))                           \
name(const unsigned long *l, unsigned long v)                           \
{                                                                       \
    unsigned long t = 0;                                                \
    unsigned long long t0 = sync_timebase();                            \
    __asm__ volatile ("mtctr %5\n"                                      \
                      ".p2align 5\n"                                    \
                      "1:\n\t"                                          \
                      FLUSH                                             \
                      barrier                                           \
                      STORE                                             \
                      "lwsync\n\t"                                      \
                      ".rept " STR(CHAIN) "\n\t"                        \
                      "addi %0,%0,1\n\t"                                \
                      ".endr\n\t"                                       \
                      "bdnz 1b"                                         \
                      : "+b"(t)                                         \
                      : "b"(l[0]), "b"(l[1]), "b"(l[2]),                \
                        "r"(v), "r"((unsigned long)ITER)                \
                      : "ctr", "memory");                               \
    t0 = sync_timebase() - t0;                                          \
    sink += t;                                                          \
    return (unsigned int)t0;                                            \
}

LOOP(c0, "sync\n\t")
LOOP(c1, "lwsync\n\t")
LOOP(c2, "eieio\n\t")
LOOP(c3, "")

typedef unsigned int (*loop_fn)(const unsigned long *, unsigned long);

static const loop_fn loops[CASES] = { c0, c1, c2, c3 };

/* The offsets from X of every line a case stores to. */
static const unsigned long offsets[] = { 0, 0x10000, 0x80 };
#define OFFSETS (sizeof(offsets) / sizeof(offsets[0]))

int main(void)
{
    unsigned int c, r, i, held = 1;
    unsigned long x = (unsigned long)(const void *)buf;
    unsigned long lines[OFFSETS];

    memset((void *)result, 0, sizeof(result));
    result[0] = REPS;
    result[1] = ITER;
    result[2] = CHAIN;
    result[3] = (unsigned int)x;

    for (i = 0; i < OFFSETS; i++) {
        lines[i] = x + offsets[i];
        *(volatile unsigned int *)lines[i] = V;
    }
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
        held &= *(volatile unsigned int *)lines[i] == V;
    result[12] = held;
    result[13] = 0x5053424Bu;
    cgov_write_frame(result, sizeof(result));
    return 0;
}
