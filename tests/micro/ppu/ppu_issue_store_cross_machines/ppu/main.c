/* PPU probe: whether a store whose bytes cross from one line the L2 does
 * not hold into a second such line takes one read-and-claim machine of
 * the L2 or two.
 *
 * F is the first line of a 4 KB + 256-byte buffer the probe owns. A loop
 * is:
 *   1. `dcbf` of 16 consecutive lines from F, then a `sync`: each later
 *      access finds its line missing in the L1 and the L2;
 *   2. the case's body (below);
 *   3. a `sync`, then CHAIN dependent `addi`.
 * Every store writes the chain's count into the probe's own buffer, and
 * no body loads. GCC gives the zero input and the chain one register,
 * because both hold 0 when the loop starts; no value read back depends
 * on the stored bytes.
 *
 * Bodies:
 *   cross n:   `std z,124 + 256 i(f)` for i below n: each store writes
 *              4 bytes of line 2 i and 4 bytes of line 2 i + 1
 *   single n:  `std z,128 i(f)` for i below n: each store writes one line
 *
 * Cases (each a loop of ITER iterations):
 *   0       no body
 *   1..4    cross n, n = 3 4 6 7
 *   5..9    single n, n = 3 4 6 7 8
 *
 * One untimed run of every case, then REPS repetitions, each one timed
 * run of every case in case order, between two time base reads.
 *
 * Payload (big-endian u32 words):
 *   0  REPS    1  ITER    2  CHAIN    3  F's low word
 *   4 + 2c, 5 + 2c  case c's smallest and largest time base ticks
 *  24  0x5053434D ("PSCM"): the probe wrote every word
 * The probe makes no system call before its output, so no step can fail.
 */

#include <string.h>

#include <sys/process.h>
#include <sys/tty.h>

#include "cgov_lv2.h"
#include "cgov_out.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define WORDS  25
#define CASES  10
#define REPS   8
#define ITER   64
#define CHAIN  256
#define LINE   128u
#define BUF_BYTES (0x1000u + 2u * LINE)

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

/* Operands: %0 the chain, %1 a pointer, %2 f, %3 z (zero), %4 ITER. */
#define CROSS(n)                                                        \
    ".set cgov_i,0\n\t"                                                 \
    ".rept " STR(n) "\n\t"                                              \
    "std %3,cgov_i*256+124(%2)\n\t"                                     \
    ".set cgov_i,cgov_i+1\n\t"                                          \
    ".endr\n\t"
#define SINGLE(n)                                                       \
    ".set cgov_i,0\n\t"                                                 \
    ".rept " STR(n) "\n\t"                                              \
    "std %3,cgov_i*128(%2)\n\t"                                         \
    ".set cgov_i,cgov_i+1\n\t"                                          \
    ".endr\n\t"
#define NOTHING ""

/* One loop: flush the 16 lines at f and `sync`, BODY, a `sync` and the
 * chain. */
#define RUN_LOOP(name, body)                                            \
static unsigned int __attribute__((noinline))                           \
name(unsigned long f)                                                   \
{                                                                       \
    unsigned long t = 0, p;                                             \
    unsigned long long t0 = sync_timebase();                            \
    __asm__ volatile ("mtctr %4\n"                                      \
                      ".p2align 5\n"                                    \
                      "1:\n\t"                                          \
                      "mr %1,%2\n\t"                                    \
                      ".rept 16\n\t"                                    \
                      "dcbf 0,%1\n\t"                                   \
                      "addi %1,%1,128\n\t"                              \
                      ".endr\n\t"                                       \
                      "sync\n\t"                                        \
                      body                                              \
                      "sync\n\t"                                        \
                      ".rept " STR(CHAIN) "\n\t"                        \
                      "addi %0,%0,1\n\t"                                \
                      ".endr\n\t"                                       \
                      "bdnz 1b"                                         \
                      : "+b"(t), "=&b"(p)                               \
                      : "b"(f), "r"(0ul), "r"((unsigned long)ITER)      \
                      : "ctr", "memory");                               \
    t0 = sync_timebase() - t0;                                          \
    sink += t;                                                          \
    return (unsigned int)t0;                                            \
}

RUN_LOOP(none, NOTHING)
RUN_LOOP(cross3, CROSS(3))
RUN_LOOP(cross4, CROSS(4))
RUN_LOOP(cross6, CROSS(6))
RUN_LOOP(cross7, CROSS(7))
RUN_LOOP(single3, SINGLE(3))
RUN_LOOP(single4, SINGLE(4))
RUN_LOOP(single6, SINGLE(6))
RUN_LOOP(single7, SINGLE(7))
RUN_LOOP(single8, SINGLE(8))

typedef unsigned int (*run_fn)(unsigned long);

static const run_fn runs[CASES] = {
    none, cross3, cross4, cross6, cross7,
    single3, single4, single6, single7, single8,
};

int main(void)
{
    unsigned int c, r;
    unsigned long f = (unsigned long)(const void *)buf;

    memset((void *)result, 0, sizeof(result));
    result[0] = REPS;
    result[1] = ITER;
    result[2] = CHAIN;
    result[3] = (unsigned int)f;
    __sync_synchronize();

    for (c = 0; c < CASES; c++) {
        result[4 + 2 * c] = 0xFFFFFFFFu;
        runs[c](f);
    }
    for (r = 0; r < REPS; r++) {
        for (c = 0; c < CASES; c++) {
            unsigned int t = runs[c](f);
            if (t < result[4 + 2 * c])
                result[4 + 2 * c] = t;
            if (t > result[5 + 2 * c])
                result[5 + 2 * c] = t;
        }
    }
    result[24] = 0x5053434Du;
    cgov_write_frame(result, sizeof(result));
    return 0;
}
