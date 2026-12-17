/* PPU probe: how long a store to a line waits after a `dcbf` of that
 * line when the L2 held the line modified and a `sync` comes between
 * the two, and what a `sync` after a run of such `dcbf` does to a loop
 * that flushes and stores its lines with no other barrier.
 *
 * A and B are two lines of the probe's buffer in different L2
 * congruence classes (B = A + 0x8000). X0 to X5 are the buffer's first
 * six lines, in classes neither A nor B is in.
 *
 * Sweep cases (ITER passes, each pass two halves, bdnz). A half is:
 *   `dcbf` of line P; `sync`; N dependent `addi`; `stw v` to line Q;
 *   `sync`; CHAIN dependent `addi`.
 * The second half swaps P and Q. Every `dcbf` flushes a line the half
 * before stored to, so the L2 holds it modified.
 *   same line (P = Q = A): the store goes to the line the `dcbf` just
 *     flushed, N `addi` after the `sync`;
 *   other line (P = A, Q = B): the store goes to the line the half
 *     before flushed, a whole chain earlier.
 * Each store misses the L2 either way. The two differ only in how long
 * ago the stored line was flushed.
 *
 *   case   kind         N
 *   0..6   same line    0, 64, 128, 192, 256, 320, 384
 *   7..13  other line   0, 64, 128, 192, 256, 320, 384
 *
 * Pass cases (ITER5 passes, bdnz), on X0 to X5; each stw writes V to
 * the first word of its line:
 *   14  six `dcbf`, six `stw`, no barrier (each `dcbf` flushes the line
 *       the pass before stored to)
 *   15  six `dcbf`, a `sync`, six `stw`
 *   16  six `dcbf`, a `sync`, six `dcbf` again (of lines the L2 does not
 *       hold), six `stw`
 *
 * One untimed run of every case, then REPS repetitions, each one timed
 * run of every case in case order, between two time base reads.
 *
 * Payload (big-endian u32 words):
 *   0  REPS    1  ITER    2  CHAIN    3  A's low word    4  ITER5
 *   5 + 9c + r   case c's time base ticks in repetition r (r < 9)
 *   158  every stored word is V after the runs (1 = yes)
 *   159  0x50465057 ("PFPW"): the probe wrote every word
 * The probe makes no system call before its output, so no step can fail.
 */

#include <string.h>

#include <sys/process.h>
#include <sys/tty.h>

#include "cgov_lv2.h"
#include "cgov_out.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define WORDS  160
#define CASES  17
#define REPS   9
#define ITER   32
#define ITER5  256
#define CHAIN  512
#define V      0x53544F52u
#define LINE   128u
#define A_OFF  0x4000u
#define B_OFF  (A_OFF + 0x8000u)
#define BUF_BYTES 0x10000u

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

/* One half: flush line FL, `sync`, N addi, store to line ST, `sync`,
 * the chain. */
#define HALF(n, fl, st)                                                 \
    "dcbf 0," fl "\n\t"                                                 \
    "sync\n\t"                                                          \
    ".rept " STR(n) "\n\t"                                              \
    "addi %0,%0,1\n\t"                                                  \
    ".endr\n\t"                                                         \
    "stw %3,0(" st ")\n\t"                                              \
    "sync\n\t"                                                          \
    ".rept " STR(CHAIN) "\n\t"                                          \
    "addi %0,%0,1\n\t"                                                  \
    ".endr\n\t"

/* ITER passes of two halves: P then Q, then Q then P. */
#define SWEEP_LOOP(name, n)                                             \
static unsigned int __attribute__((noinline))                           \
name(unsigned long p, unsigned long q, unsigned long v)                 \
{                                                                       \
    unsigned long t = 0;                                                \
    unsigned long long t0 = sync_timebase();                            \
    __asm__ volatile ("mtctr %4\n"                                      \
                      ".p2align 5\n"                                    \
                      "1:\n\t"                                          \
                      HALF(n, "%1", "%2")                               \
                      HALF(n, "%2", "%1")                               \
                      "bdnz 1b"                                         \
                      : "+b"(t)                                         \
                      : "b"(p), "b"(q), "r"(v), "r"((unsigned long)ITER) \
                      : "ctr", "memory");                               \
    t0 = sync_timebase() - t0;                                          \
    sink += t;                                                          \
    return (unsigned int)t0;                                            \
}

SWEEP_LOOP(sweep0, 0)
SWEEP_LOOP(sweep64, 64)
SWEEP_LOOP(sweep128, 128)
SWEEP_LOOP(sweep192, 192)
SWEEP_LOOP(sweep256, 256)
SWEEP_LOOP(sweep320, 320)
SWEEP_LOOP(sweep384, 384)

#define FLUSH6                                                          \
    "mr %1,%2\n\t"                                                      \
    ".rept 6\n\t"                                                       \
    "dcbf 0,%1\n\t"                                                     \
    "addi %1,%1,128\n\t"                                                \
    ".endr\n\t"

/* ITER5 passes of PRE, six `dcbf`, MID and six `stw`. */
#define PASS_LOOP(name, pre, mid)                                       \
static unsigned int __attribute__((noinline))                           \
name(unsigned long x, unsigned long v)                                  \
{                                                                       \
    unsigned long p;                                                    \
    unsigned long long t0 = sync_timebase();                            \
    __asm__ volatile ("mtctr %3\n"                                      \
                      ".p2align 5\n"                                    \
                      "1:\n\t"                                          \
                      pre                                               \
                      FLUSH6                                            \
                      mid "\n\t"                                        \
                      ".set cgov_i,0\n\t"                               \
                      ".rept 6\n\t"                                     \
                      "stw %0,cgov_i*128(%2)\n\t"                       \
                      ".set cgov_i,cgov_i+1\n\t"                        \
                      ".endr\n\t"                                       \
                      "bdnz 1b"                                         \
                      : "+r"(v), "=&b"(p)                               \
                      : "b"(x), "r"((unsigned long)ITER5)               \
                      : "ctr", "memory");                               \
    t0 = sync_timebase() - t0;                                          \
    return (unsigned int)t0;                                            \
}

PASS_LOOP(pass_plain, "", "")
PASS_LOOP(pass_sync, "", "sync")
PASS_LOOP(pass_absent, FLUSH6 "sync\n\t", "")

static unsigned int sweep(unsigned int k, unsigned long p, unsigned long q)
{
    switch (k) {
    case 0: return sweep0(p, q, V);
    case 1: return sweep64(p, q, V);
    case 2: return sweep128(p, q, V);
    case 3: return sweep192(p, q, V);
    case 4: return sweep256(p, q, V);
    case 5: return sweep320(p, q, V);
    default: return sweep384(p, q, V);
    }
}

static unsigned int run(unsigned int c, unsigned long x)
{
    unsigned long a = x + A_OFF;
    unsigned long b = x + B_OFF;
    if (c < 7)
        return sweep(c, a, a);
    if (c < 14)
        return sweep(c - 7, a, b);
    switch (c) {
    case 14: return pass_plain(x, V);
    case 15: return pass_sync(x, V);
    default: return pass_absent(x, V);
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
    result[3] = (unsigned int)(x + A_OFF);
    result[4] = ITER5;

    /* Every word a store writes holds V already. */
    for (i = 0; i < 6; i++)
        *(volatile unsigned int *)(x + i * LINE) = V;
    *(volatile unsigned int *)(x + A_OFF) = V;
    *(volatile unsigned int *)(x + B_OFF) = V;
    __sync_synchronize();

    for (c = 0; c < CASES; c++)
        run(c, x);
    for (r = 0; r < REPS; r++)
        for (c = 0; c < CASES; c++)
            result[5 + 9 * c + r] = run(c, x);
    for (i = 0; i < 6; i++)
        held &= *(volatile unsigned int *)(x + i * LINE) == V;
    held &= *(volatile unsigned int *)(x + A_OFF) == V;
    held &= *(volatile unsigned int *)(x + B_OFF) == V;
    result[158] = held;
    result[159] = 0x50465057u;
    cgov_write_frame(result, sizeof(result));
    return 0;
}
