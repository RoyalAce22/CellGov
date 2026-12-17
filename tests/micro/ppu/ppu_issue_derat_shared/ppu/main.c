/* PPU probe: whether the two PPE hardware threads share the ways of the
 * data ERAT, so that the other thread's entries take the ways of a class
 * from this thread's entries.
 *
 * The data ERAT has 32 classes of 2 ways, and bits 12 to 16 of an
 * effective address pick the class, so blocks 128 KB apart share a
 * class. Every buffer is 64 KB aligned. Line 37 of a block is at 0x1280
 * and line 38 at 0x1300, both in the 4 KB block at 0x1000.
 *
 *   H    line 5 of the block at buffer A + 0x3000. Every pass loads it
 *        twice, so each load of H hits the L1.
 *   CTL  the sibling's flags and round count, in buffer A at 0x4000.
 *   C    a 512 KB buffer. Three of its classes are named here:
 *        class K holds the blocks at C + 0x1000 + 128 KB * i, class S
 *        those at C + 0x2000 + 128 KB * i, and class E those at
 *        C + 0x3000 + 128 KB * i.
 *
 * The main thread loads line 37 of its blocks and the sibling line 38,
 * so the two threads share no L1 set. Built, buffer A is at 0x10020000
 * and C at 0x10030000: H is in class 3, CTL in class 4, and K, S and E
 * are classes 17, 18 and 19.
 *
 * Each phase starts one sibling running one loop, measures the
 * sibling's rate while the main thread sleeps, then times four loops on
 * the main thread beside it. Phase 0 runs no sibling. The sibling's
 * round is 64 passes of four loads, then a bdnz.
 *
 *   phase  the sibling loads
 *   0      (no sibling)
 *   1      one block of class S (C + 0x2000)
 *   2      one block of class K that the main thread does not load
 *          (C + 0x41000)
 *   3      the main thread's first block of class K (C + 0x1000)
 *   4      two blocks of class K in turn (C + 0x41000, C + 0x61000)
 *   5      two blocks of class S in turn (C + 0x42000, C + 0x62000)
 *
 * r12 is the chain: r10 holds H, each line holds zero, and a load on the
 * chain is followed by `add 12,10,11`, so r12 stays H and the next load's
 * address waits for the one before. r15 holds 1.
 *
 *   P   = ld 11,0(12); add 12,10,11                        H
 *   TN  = nop; addis 25,25,1; rlwinm 25,25,0,13,31
 *   K2  = ldx 11,29,19; add 12,10,11;
 *         addis 19,19,2; rlwinm 19,19,0,14,31     K: C + 0x1000, C + 0x21000
 *   K1  = ldx 11,29,17; add 12,10,11;
 *         addis 17,17,2; rlwinm 17,17,0,15,31     K: C + 0x1000 only
 *   KE  = ldx 11,30,18; add 12,10,11;
 *         addis 18,18,2; rlwinm 18,18,0,14,31     E: C + 0x3000, C + 0x23000
 *   W(k) = k x mulld 12,12,15
 *
 *   loop   timed (ITER iterations, bdnz)
 *   0      P TN P W(40)
 *   1      P K2 P W(40)
 *   2      P K1 P W(40)
 *   3      P KE P W(40)
 *
 * The main thread runs at priority 1001 and the sibling at 2000, so the
 * two hold the PPE's two hardware threads.
 *
 * Payload: big-endian u64 words. Loop L = 4 * phase + loop:
 *   2L, 2L + 1     the loop's smallest and largest time-base delta of
 *                  REPS runs
 *   48 + L         the sibling's rounds while the loop's runs ran
 *   72 + L         the time-base ticks those runs took (REPS + 1 runs:
 *                  one warms the loop)
 * Phase p:
 *   96 + 2p        the sibling's rounds while the main thread slept
 *   97 + 2p        the time-base ticks of that sleep
 *   108 + p        the sibling's create rc (all ones: none created)
 *   114 + p        its join rc (all ones: not joined)
 *   120 + p        its exit value (expected 0x5157)
 *   126 + p        1 when it reported it runs
 * Word 132: the sum of the chain registers (keeps each loop live).
 * Word 133: REPS. Word 134: the low 16 bits of buffers A and C, ORed (0).
 * Word 135: the ERAT class of the last sibling's stack. Word 136: the
 * ERAT class of the main thread's stack.
 * Word 137: 0x50444553 ("PDES"): the probe wrote every word.
 */

#include <sys/process.h>
#include <sys/thread.h>
#include <sys/tty.h>

#include "cgov_lv2.h"
#include "cgov_ppu.h"
#include "cgov_out.h"

#define MAIN_PRIORITY  1001
#define LOWER_PRIORITY 2000

SYS_PROCESS_PARAM(MAIN_PRIORITY, 0x10000)

#define PHASES  6
#define LOOPS   4
#define WORDS   138
#define PAYLOAD (WORDS * 8)
#define REPS    9
#define ITER    1024

#define W_ROUNDS  48
#define W_TICKS   72
#define W_ALONE   96
#define W_CREATE  108
#define W_JOIN    114
#define W_EXIT    120
#define W_STARTED 126
#define W_SUM     132

#define LINE      128u
#define A_BYTES   (64u * 1024u)
#define C_BYTES   (512u * 1024u)
#define H_OFF     (0x3000u + 5u * LINE)
#define CTL_OFF   0x4000u
#define MAIN_SET  (37u * LINE)
#define SIB_SET   (38u * LINE)

/* The sibling stops at the stop flag, or 10 s of time base after it
 * starts, whichever comes first. */
#define SIBLING_LIMIT_TB (79800000ull * 10ull)
/* The main thread waits at most 1 s for the sibling to start. */
#define START_WAIT_TB 79800000ull
/* The sleep the sibling's own rate is measured over. */
#define ALONE_US 50000

static volatile unsigned char out[PAYLOAD] __attribute__((aligned(128)));
static unsigned char a_buf[A_BYTES] __attribute__((aligned(65536)));
static unsigned char c_buf[C_BYTES] __attribute__((aligned(65536)));
static u64 sink;

/* The flags both threads read, in a block of class 4. */
struct ctl {
    volatile unsigned int started;
    volatile unsigned int stop;
    volatile unsigned int phase;
    volatile unsigned int stack_class;
    volatile u64 rounds;
};

#define EA(p) ((u64)(unsigned long)(const void *)(p))
#define CTL ((struct ctl *)(void *)(a_buf + CTL_OFF))

static struct cg_thread_param sibling_param __attribute__((aligned(8)));

CGOV_DEFINE_PUT(out)

/* One sibling round: 64 passes of four loads from base `b`, offset `o`
 * stepping 128 KB and masked to one block (MB 15) or two (MB 14). */
#define SIBLING_ROUND(MB)                                               \
    __asm__ volatile (                                                  \
        "li 14,64\n"                                                    \
        "mtctr 14\n"                                                    \
        "1:\n"                                                          \
        ".rept 4\n"                                                     \
        "ldx 15,%1,%0\n"                                                \
        "addis %0,%0,2\n"                                               \
        "rlwinm %0,%0,0," #MB ",31\n"                                   \
        ".endr\n"                                                       \
        "bdnz 1b\n"                                                     \
        : "+b"(o)                                                       \
        : "b"(b)                                                        \
        : "r14", "r15", "ctr", "memory")

static void sibling_entry(void *arg)
{
    u64 start = timebase();
    unsigned p = CTL->phase;
    unsigned long b = EA(c_buf) + SIB_SET;
    unsigned long o = 0;
    unsigned two = p >= 4;
    (void)arg;
    if (p == 1 || p == 5)
        b += 0x1000u;
    if (p == 2 || p >= 4)
        b += 0x40000u;
    CTL->stack_class = (unsigned)((EA(&start) >> 12) & 31u);
    CTL->started = 1;
    while (!CTL->stop && timebase() - start < SIBLING_LIMIT_TB) {
        if (two)
            SIBLING_ROUND(14);
        else
            SIBLING_ROUND(15);
        CTL->rounds = CTL->rounds + 1;
    }
    syscall1_noreturn(SYS_PPU_THREAD_EXIT, 0x5157);
    for (;;) { }
}

#define P  "ld 11,0(12)\n" "add 12,10,11\n"
#define TN "nop\n" "addis 25,25,1\n" "rlwinm 25,25,0,13,31\n"
#define K2 "ldx 11,29,19\n" "add 12,10,11\n" \
           "addis 19,19,2\n" "rlwinm 19,19,0,14,31\n"
#define K1 "ldx 11,29,17\n" "add 12,10,11\n" \
           "addis 17,17,2\n" "rlwinm 17,17,0,15,31\n"
#define KE "ldx 11,30,18\n" "add 12,10,11\n" \
           "addis 18,18,2\n" "rlwinm 18,18,0,14,31\n"
#define W(k) ".rept " #k "\n" "mulld 12,12,15\n" ".endr\n"

static u64 k1_off;
static u64 k2_off;
static u64 ke_off;

#define PROBE(name, x)                                                  \
    static u64 __attribute__((noinline)) name(u64 n)                    \
    {                                                                   \
        register u64 h __asm__("10") = EA(a_buf) + H_OFF;               \
        register u64 p __asm__("12") = EA(a_buf) + H_OFF;               \
        register u64 one __asm__("15") = 1;                             \
        register u64 o1 __asm__("17") = k1_off;                         \
        register u64 oe __asm__("18") = ke_off;                         \
        register u64 o2 __asm__("19") = k2_off;                         \
        register u64 kb __asm__("29") = EA(c_buf) + MAIN_SET;           \
        register u64 eb __asm__("30") = EA(c_buf) + 0x2000u + MAIN_SET; \
        u64 t0 = timebase();                                            \
        __asm__ volatile (                                              \
            "mtctr %[n]\n" ".p2align 5\n" "1:\n"                        \
            P x P W(40)                                                 \
            "bdnz 1b\n"                                                 \
            : "+r"(p), "+r"(o1), "+r"(oe), "+r"(o2)                     \
            : [n] "r"(n), "r"(h), "r"(one), "r"(kb), "r"(eb)            \
            : "r11", "r25", "ctr", "memory");                           \
        k1_off = o1;                                                    \
        ke_off = oe;                                                    \
        k2_off = o2;                                                    \
        sink += p;                                                      \
        return timebase() - t0;                                         \
    }

PROBE(loop_tn, TN)
PROBE(loop_k2, K2)
PROBE(loop_k1, K1)
PROBE(loop_ke, KE)

static u64 run_loop(unsigned c)
{
    switch (c) {
    case 0: return loop_tn(ITER);
    case 1: return loop_k2(ITER);
    case 2: return loop_k1(ITER);
    default: return loop_ke(ITER);
    }
}

/* Time loop `c` REPS times as loop `loop`, with the sibling's rounds
 * and the ticks the runs took. */
static void timed(unsigned loop, unsigned c)
{
    u64 lo = ~0ull, hi = 0;
    u64 before = CTL->rounds;
    u64 t0 = timebase();
    unsigned r;
    run_loop(c);
    for (r = 0; r < REPS; r++) {
        u64 t = run_loop(c);
        if (t < lo)
            lo = t;
        if (t > hi)
            hi = t;
    }
    put(W_TICKS + loop, timebase() - t0);
    put(W_ROUNDS + loop, CTL->rounds - before);
    put(2 * loop, lo);
    put(2 * loop + 1, hi);
}

int main(void)
{
    unsigned i, p, c;
    u64 here = 0;

    for (i = 0; i < PAYLOAD; i++)
        out[i] = 0;

    for (p = 0; p < PHASES; p++) {
        unsigned long long tid = 0, retval = 0;
        s32 rc;
        put(W_CREATE + p, ~0ull);
        put(W_JOIN + p, ~0ull);
        if (p == 0) {
            for (c = 0; c < LOOPS; c++)
                timed(LOOPS * p + c, c);
            continue;
        }
        CTL->started = 0;
        CTL->stop = 0;
        CTL->rounds = 0;
        CTL->phase = p;
        __sync_synchronize();
        rc = cgov_ppu_thread_create(
            &tid, make_thread_param(&sibling_param, (const void *)&sibling_entry),
            0, 0, LOWER_PRIORITY, 0x4000, THREAD_JOINABLE, 0);
        put(W_CREATE + p, (u64)(s64)rc);
        if (rc != 0)
            continue;
        {
            u64 t0 = timebase();
            u64 before;
            while (!CTL->started && timebase() - t0 < START_WAIT_TB) {
            }
            put(W_STARTED + p, CTL->started);
            before = CTL->rounds;
            t0 = timebase();
            syscall1_s32(SYS_TIMER_USLEEP, ALONE_US);
            put(W_ALONE + 1 + 2 * p, timebase() - t0);
            put(W_ALONE + 2 * p, CTL->rounds - before);
        }
        for (c = 0; c < LOOPS; c++)
            timed(LOOPS * p + c, c);
        CTL->stop = 1;
        put(W_JOIN + p, (u64)(s64)syscall2_s32(SYS_PPU_THREAD_JOIN, tid, (unsigned long)&retval));
        put(W_EXIT + p, retval);
    }
    put(W_SUM, sink);
    put(W_SUM + 1, REPS);
    put(W_SUM + 2, (EA(a_buf) | EA(c_buf)) & 0xFFFFull);
    put(W_SUM + 3, CTL->stack_class);
    put(W_SUM + 4, (EA(&here) >> 12) & 31u);
    put(W_SUM + 5, 0x50444553ull);

    cgov_write_frame(out, PAYLOAD);
    return 0;
}
