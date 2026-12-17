/* PPU probe: whether the loop that flushes a pair of lines of one L2
 * congruence class, syncs and stores to them at once still runs fast
 * when the sync follows many dcbf, a dcbf behind the pair, a third dcbf
 * of the pair's class, or an lwsync in place of the sync.
 *
 * X is the first line of the probe's buffer. The L2 has 512 sets of
 * 128-byte lines, so lines 64 KB apart share one L2 congruence class:
 *   A  = X     A' = X + 0x10000   A'' = X + 0x20000   (class a)
 *   B  = X + 0x80                                      (class a + 1)
 *   O1..O6 = X + 0x100, 0x180, 0x200, 0x280, 0x300, 0x380
 *                                  (classes a + 2 to a + 7, one each)
 * Each loop runs its flushes, a sync (an lwsync in shape 7), its stores,
 * one lwsync and CHAIN dependent addi. Each stw writes the word already
 * there, the value V, so every flushed line is modified.
 *
 *   shape  flushes                 stores
 *   0      A, A'                   A, A'
 *   1      O1..O6, A, A'           A, A', O1..O6
 *   2      O1..O6                  O1..O6
 *   3      O1..O6, A, A', B        A, A', B, O1..O6
 *   4      O1..O6, A, B, A'        A, A', B, O1..O6
 *   5      A, A', A''              A, A', A''
 *   6      A, A', B                A, A', B
 *   7      A, A' (lwsync)          A, A'
 *
 * One untimed run of every case, then REPS repetitions, each one timed
 * run of every case in case order, between two time base reads.
 *
 * Payload (big-endian u32 words):
 *   0  REPS    1  ITER    2  CHAIN    3  X's low word
 *   4 + 2c, 5 + 2c  shape c's smallest and largest time base ticks
 *  20  every stored word is V after the runs (1 = yes)
 *  21  0x50534643 ("PSFC"): the probe wrote every word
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
#define BUF_BYTES (0x20000u + 0x400u)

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

/* The lines: A %1, A' %2, B %3, A'' %4, O1..O6 %5 to %10; V %11. */
#define DC(n) "dcbf 0,%" #n "\n\t"
#define ST(n) "stw %11,0(%" #n ")\n\t"
#define DC_O  DC(5) DC(6) DC(7) DC(8) DC(9) DC(10)
#define ST_O  ST(5) ST(6) ST(7) ST(8) ST(9) ST(10)

/* One loop: FLUSH, FBAR, STORE, an lwsync and the chain. */
#define LOOP(name, flush, fbar, store)                                  \
static unsigned int __attribute__((noinline))                           \
name(const unsigned long *l, unsigned long v)                           \
{                                                                       \
    unsigned long t = 0;                                                \
    unsigned long long t0 = sync_timebase();                            \
    __asm__ volatile ("mtctr %12\n"                                     \
                      ".p2align 5\n"                                    \
                      "1:\n\t"                                          \
                      flush                                             \
                      fbar "\n\t"                                       \
                      store                                             \
                      "lwsync\n\t"                                      \
                      ".rept " STR(CHAIN) "\n\t"                        \
                      "addi %0,%0,1\n\t"                                \
                      ".endr\n\t"                                       \
                      "bdnz 1b"                                         \
                      : "+b"(t)                                         \
                      : "b"(l[0]), "b"(l[1]), "b"(l[2]), "b"(l[3]),     \
                        "b"(l[4]), "b"(l[5]), "b"(l[6]), "b"(l[7]),     \
                        "b"(l[8]), "b"(l[9]),                           \
                        "r"(v), "r"((unsigned long)ITER)                \
                      : "ctr", "memory");                               \
    t0 = sync_timebase() - t0;                                          \
    sink += t;                                                          \
    return (unsigned int)t0;                                            \
}

LOOP(s0, DC(1) DC(2), "sync", ST(1) ST(2))
LOOP(s1, DC_O DC(1) DC(2), "sync", ST(1) ST(2) ST_O)
LOOP(s2, DC_O, "sync", ST_O)
LOOP(s3, DC_O DC(1) DC(2) DC(3), "sync", ST(1) ST(2) ST(3) ST_O)
LOOP(s4, DC_O DC(1) DC(3) DC(2), "sync", ST(1) ST(2) ST(3) ST_O)
LOOP(s5, DC(1) DC(2) DC(4), "sync", ST(1) ST(2) ST(4))
LOOP(s6, DC(1) DC(2) DC(3), "sync", ST(1) ST(2) ST(3))
LOOP(s7, DC(1) DC(2), "lwsync", ST(1) ST(2))

typedef unsigned int (*loop_fn)(const unsigned long *, unsigned long);

static const loop_fn loops[CASES] = { s0, s1, s2, s3, s4, s5, s6, s7 };

/* The offsets from X of every line a case stores to. */
static const unsigned long offsets[] = {
    0, 0x10000, 0x80, 0x20000, 0x100, 0x180, 0x200, 0x280, 0x300, 0x380
};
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
    result[20] = held;
    result[21] = 0x50534643u;
    cgov_write_frame(result, sizeof(result));
    return 0;
}
