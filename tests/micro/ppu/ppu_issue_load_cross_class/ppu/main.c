/* PPU probe: in which L2 congruence class a load that crosses from one
 * line into a second line waits for a read-and-claim machine, and
 * whether a first line the L2 holds waits for one.
 *
 * X is the first line of a 64 KB + 384-byte buffer the probe owns. The
 * lines used are L0 = X, L1 = X + 128, L0a = X + 0x10000 and L1a =
 * X + 0x10080. The L2 has 512 sets of 128-byte lines, so L0a is in L0's
 * congruence class and L1a is in L1's; the line at X + 256, O, is in a
 * third class. A loop is:
 *   1. `dcbf` of L0, L1, L0a, L1a and O, then a `sync`: each later
 *      access finds its line missing in the L1 and the L2;
 *   2. in a case that holds L0, `lwz` of L0 and a `sync`: the L2 holds L0
 *      and not L1;
 *   3. `lwz a,0(S)` for the case's line S, which takes a read-and-claim
 *      machine in S's class, then `ld b,124(L0)`, which reads the last
 *      4 bytes of L0 and the first 4 bytes of L1;
 *   4. a `sync`, then CHAIN dependent `addi`.
 * No loaded value is used. Every load reads the probe's own buffer. The
 * registers are fixed: r5 L0, r6 L0a, r7 L1a, r8 O, r9 the chain, r10
 * a, r11 the count, r12 a scratch and b.
 *
 * Cases (each a loop of ITER iterations):
 *   0  L0 and L1 missing;  S = O     1  L0 and L1 missing;  S = L0a
 *   2  L0 and L1 missing;  S = L1a
 *   3  L0 held, L1 missing; S = O    4  L0 held, L1 missing; S = L0a
 *   5  L0 held, L1 missing; S = L1a
 *
 * One untimed run of every case, then REPS repetitions, each one timed
 * run of every case in case order, between two time base reads.
 *
 * Payload (big-endian u32 words):
 *   0  REPS    1  ITER    2  CHAIN    3  X's low word
 *   4 + 2c, 5 + 2c  case c's smallest and largest time base ticks
 *  16  0x504C4343 ("PLCC"): the probe wrote every word
 * The probe makes no system call before its output, so no step can fail.
 */

#include <string.h>

#include <sys/process.h>
#include <sys/tty.h>

#include "cgov_lv2.h"
#include "cgov_out.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define WORDS  17
#define CASES  6
#define REPS   8
#define ITER   64
#define CHAIN  256
#define LINE   128u
#define BUF_BYTES (0x10000u + 3u * LINE)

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

/* One loop: flush the five lines, optionally hold L0, the load of the
 * line at register S, the crossing load, a `sync` and the chain. */
#define RUN_LOOP(name, hold, second)                                    \
static unsigned int __attribute__((noinline))                           \
name(unsigned long x)                                                   \
{                                                                       \
    register unsigned long l0 __asm__("r5") = x;                        \
    register unsigned long l0a __asm__("r6") = x + 0x10000;             \
    register unsigned long l1a __asm__("r7") = x + 0x10080;             \
    register unsigned long o __asm__("r8") = x + 256;                   \
    register unsigned long t __asm__("r9") = 0;                         \
    register unsigned long a __asm__("r10");                            \
    register unsigned long n __asm__("r11") = ITER;                     \
    register unsigned long s __asm__("r12");                            \
    unsigned long long t0 = sync_timebase();                            \
    __asm__ volatile ("mtctr %6\n"                                      \
                      ".p2align 5\n"                                    \
                      "1:\n\t"                                          \
                      "dcbf 0,%1\n\t"                                   \
                      "addi %7,%1,128\n\t"                              \
                      "dcbf 0,%7\n\t"                                   \
                      "dcbf 0,%2\n\t"                                   \
                      "dcbf 0,%3\n\t"                                   \
                      "dcbf 0,%4\n\t"                                   \
                      "sync\n\t"                                        \
                      hold                                              \
                      "lwz %5," second "\n\t"                           \
                      "ld %7,124(%1)\n\t"                               \
                      "sync\n\t"                                        \
                      ".rept " STR(CHAIN) "\n\t"                        \
                      "addi %0,%0,1\n\t"                                \
                      ".endr\n\t"                                       \
                      "bdnz 1b"                                         \
                      : "+b"(t), "+b"(l0), "+b"(l0a), "+b"(l1a),        \
                        "+b"(o), "=&r"(a), "+r"(n), "=&b"(s)            \
                      :                                                 \
                      : "ctr", "memory");                               \
    t0 = sync_timebase() - t0;                                          \
    sink += t;                                                          \
    return (unsigned int)t0;                                            \
}

#define NO_HOLD ""
#define HOLD    "lwz %7,0(%1)\n\tsync\n\t"
#define AT_O    "0(%4)"
#define AT_L0A  "0(%2)"
#define AT_L1A  "0(%3)"

RUN_LOOP(miss_other, NO_HOLD, AT_O)
RUN_LOOP(miss_l0a, NO_HOLD, AT_L0A)
RUN_LOOP(miss_l1a, NO_HOLD, AT_L1A)
RUN_LOOP(held_other, HOLD, AT_O)
RUN_LOOP(held_l0a, HOLD, AT_L0A)
RUN_LOOP(held_l1a, HOLD, AT_L1A)

typedef unsigned int (*run_fn)(unsigned long);

static const run_fn runs[CASES] = {
    miss_other, miss_l0a, miss_l1a, held_other, held_l0a, held_l1a,
};

int main(void)
{
    unsigned int c, r;
    unsigned long x = (unsigned long)(const void *)buf;

    memset((void *)result, 0, sizeof(result));
    result[0] = REPS;
    result[1] = ITER;
    result[2] = CHAIN;
    result[3] = (unsigned int)x;
    __sync_synchronize();

    for (c = 0; c < CASES; c++) {
        result[4 + 2 * c] = 0xFFFFFFFFu;
        runs[c](x);
    }
    for (r = 0; r < REPS; r++) {
        for (c = 0; c < CASES; c++) {
            unsigned int t = runs[c](x);
            if (t < result[4 + 2 * c])
                result[4 + 2 * c] = t;
            if (t > result[5 + 2 * c])
                result[5 + 2 * c] = t;
        }
    }
    result[16] = 0x504C4343u;
    cgov_write_frame(result, sizeof(result));
    return 0;
}
