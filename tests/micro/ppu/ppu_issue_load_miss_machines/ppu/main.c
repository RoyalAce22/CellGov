/* PPU probe: whether load misses and touches of lines the L2 does not
 * hold take the L2's read-and-claim machines that store misses take.
 *
 * X is the first line of a 64 KB + 256-byte buffer the probe owns; F =
 * X + 0x8000 is the first of a run of lines no loop writes. The lines at
 * X and the lines at F are in different L2 congruence classes. A loop is:
 *   1. `dcbf` of 8 consecutive lines from X and 8 from F, then a `sync`:
 *      each later access finds its line missing in the L1 and the L2;
 *   2. the case's body (below);
 *   3. a `sync`, then CHAIN dependent `addi`.
 * Each store writes the word already there, the value V.
 *
 * Bodies:
 *   touch n:     `dcbt` of n consecutive lines from F, then `stw v,0(x)`
 *   load n:      `lwz` of n consecutive lines from F into r14 up, no use
 *                of the loaded words, then `stw v,0(x)`
 *   touch n bare, load n bare: the same with no `stw`
 *   stores m:    `stw v,128 i(x)` for i below m, then `lwz r14,0(f)` and
 *                an `add` of r14 into the chain
 *
 * Cases (each a loop of ITER iterations):
 *   0..7    touch n, n = 0 1 2 4 5 6 7 8
 *   8..14   load n, n = 1 2 4 5 6 7 8
 *   15 16   touch 6 bare, touch 8 bare
 *   17 18   load 6 bare, load 8 bare
 *   19..22  stores m, m = 0 5 6 7
 *
 * One untimed run of every case, then REPS repetitions, each one timed
 * run of every case in case order, between two time base reads.
 *
 * Payload (big-endian u32 words):
 *   0  REPS    1  ITER    2  CHAIN    3  X's low word
 *   4 + 2c, 5 + 2c  case c's smallest and largest time base ticks
 *  50  every stored word is V after the runs (1 = yes)
 *  51  0x504C4D4D ("PLMM"): the probe wrote every word
 * The probe makes no system call before its output, so no step can fail.
 */

#include <string.h>

#include <sys/process.h>
#include <sys/tty.h>

#include "cgov_lv2.h"
#include "cgov_out.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define WORDS  52
#define CASES  23
#define REPS   8
#define ITER   64
#define CHAIN  256
#define V      0x53544F52u
#define LINE   128u
#define FAR    0x8000u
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

/* Operands: %0 the chain, %1 x, %2 a pointer, %3 f, %4 v, %5 ITER. */
#define TOUCHES(n)                                                      \
    "mr %2,%3\n\t"                                                      \
    ".rept " STR(n) "\n\t"                                              \
    "dcbt 0,%2\n\t"                                                     \
    "addi %2,%2,128\n\t"                                                \
    ".endr\n\t"
#define LOADS(n)                                                        \
    ".set cgov_i,0\n\t"                                                 \
    ".rept " STR(n) "\n\t"                                              \
    "lwz 14+cgov_i,cgov_i*128(%3)\n\t"                                  \
    ".set cgov_i,cgov_i+1\n\t"                                          \
    ".endr\n\t"
#define STORES(m)                                                       \
    ".set cgov_i,0\n\t"                                                 \
    ".rept " STR(m) "\n\t"                                              \
    "stw %4,cgov_i*128(%1)\n\t"                                         \
    ".set cgov_i,cgov_i+1\n\t"                                          \
    ".endr\n\t"
#define USED_LOAD "lwz 14,0(%3)\n\tadd %0,%0,14\n\t"
#define NOTHING ""

/* One loop: flush the lines at x and f and `sync`, BODY, a `sync` and
 * the chain. */
#define RUN_LOOP(name, body)                                            \
static unsigned int __attribute__((noinline))                           \
name(unsigned long x, unsigned long f, unsigned long v)                 \
{                                                                       \
    unsigned long t = 0, p;                                             \
    unsigned long long t0 = sync_timebase();                            \
    __asm__ volatile ("mtctr %5\n"                                      \
                      ".p2align 5\n"                                    \
                      "1:\n\t"                                          \
                      "mr %2,%1\n\t"                                    \
                      ".rept 8\n\t"                                     \
                      "dcbf 0,%2\n\t"                                   \
                      "addi %2,%2,128\n\t"                              \
                      ".endr\n\t"                                       \
                      "mr %2,%3\n\t"                                    \
                      ".rept 8\n\t"                                     \
                      "dcbf 0,%2\n\t"                                   \
                      "addi %2,%2,128\n\t"                              \
                      ".endr\n\t"                                       \
                      "sync\n\t"                                        \
                      body                                              \
                      "sync\n\t"                                        \
                      ".rept " STR(CHAIN) "\n\t"                        \
                      "addi %0,%0,1\n\t"                                \
                      ".endr\n\t"                                       \
                      "bdnz 1b"                                         \
                      : "+b"(t), "+b"(x), "=&b"(p)                      \
                      : "b"(f), "r"(v), "r"((unsigned long)ITER)        \
                      : "r14", "r15", "r16", "r17", "r18", "r19",       \
                        "r20", "r21", "ctr", "memory");                 \
    t0 = sync_timebase() - t0;                                          \
    sink += t;                                                          \
    return (unsigned int)t0;                                            \
}

RUN_LOOP(touch0, TOUCHES(0) STORES(1))
RUN_LOOP(touch1, TOUCHES(1) STORES(1))
RUN_LOOP(touch2, TOUCHES(2) STORES(1))
RUN_LOOP(touch4, TOUCHES(4) STORES(1))
RUN_LOOP(touch5, TOUCHES(5) STORES(1))
RUN_LOOP(touch6, TOUCHES(6) STORES(1))
RUN_LOOP(touch7, TOUCHES(7) STORES(1))
RUN_LOOP(touch8, TOUCHES(8) STORES(1))
RUN_LOOP(load1, LOADS(1) STORES(1))
RUN_LOOP(load2, LOADS(2) STORES(1))
RUN_LOOP(load4, LOADS(4) STORES(1))
RUN_LOOP(load5, LOADS(5) STORES(1))
RUN_LOOP(load6, LOADS(6) STORES(1))
RUN_LOOP(load7, LOADS(7) STORES(1))
RUN_LOOP(load8, LOADS(8) STORES(1))
RUN_LOOP(touch6_bare, TOUCHES(6) NOTHING)
RUN_LOOP(touch8_bare, TOUCHES(8) NOTHING)
RUN_LOOP(load6_bare, LOADS(6) NOTHING)
RUN_LOOP(load8_bare, LOADS(8) NOTHING)
RUN_LOOP(stores0, STORES(0) USED_LOAD)
RUN_LOOP(stores5, STORES(5) USED_LOAD)
RUN_LOOP(stores6, STORES(6) USED_LOAD)
RUN_LOOP(stores7, STORES(7) USED_LOAD)

typedef unsigned int (*run_fn)(unsigned long, unsigned long, unsigned long);

static const run_fn runs[CASES] = {
    touch0, touch1, touch2, touch4, touch5, touch6, touch7, touch8,
    load1, load2, load4, load5, load6, load7, load8,
    touch6_bare, touch8_bare, load6_bare, load8_bare,
    stores0, stores5, stores6, stores7,
};

int main(void)
{
    unsigned int c, r, i, held = 1;
    unsigned long x = (unsigned long)(const void *)buf;
    unsigned long f = x + FAR;

    memset((void *)result, 0, sizeof(result));
    result[0] = REPS;
    result[1] = ITER;
    result[2] = CHAIN;
    result[3] = (unsigned int)x;

    /* Every word a store writes holds V already. */
    for (i = 0; i < 8; i++)
        *(volatile unsigned int *)(x + i * LINE) = V;
    __sync_synchronize();

    for (c = 0; c < CASES; c++) {
        result[4 + 2 * c] = 0xFFFFFFFFu;
        runs[c](x, f, V);
    }
    for (r = 0; r < REPS; r++) {
        for (c = 0; c < CASES; c++) {
            unsigned int t = runs[c](x, f, V);
            if (t < result[4 + 2 * c])
                result[4 + 2 * c] = t;
            if (t > result[5 + 2 * c])
                result[5 + 2 * c] = t;
        }
    }
    for (i = 0; i < 8; i++)
        held &= *(volatile unsigned int *)(x + i * LINE) == V;
    result[50] = held;
    result[51] = 0x504C4D4Du;
    cgov_write_frame(result, sizeof(result));
    return 0;
}
