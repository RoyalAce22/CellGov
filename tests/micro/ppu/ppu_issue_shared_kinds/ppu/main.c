/* PPU probe: which work of a sibling PPE hardware thread slows the
 * other thread's sync and store misses. Each phase starts one sibling
 * running one loop, measures the sibling's rate while the main thread
 * sleeps, then times four loops on the main thread beside it. Phase 0
 * runs no sibling.
 *
 *   phase  sibling (one round: four passes of its loop, bdnz)
 *   0      none
 *   1      independent addi
 *   2      four sync
 *   3      six stw to six lines the L2 holds
 *   4      dcbf of six lines, then a sync
 *   5      dcbf of six lines, then six stw to them, no sync
 *   6      dcbf of six lines, a sync, then six stw to them
 *
 * The sibling's lines are eight lines past 128 KB into the probe's
 * buffer, in L2 congruence classes the main thread's lines are not in.
 *
 *   loop   timed (ITER iterations, bdnz); each flushes its lines with
 *          dcbf and a sync, runs its stw, one barrier, then CHAIN
 *          dependent addi
 *   0      no stw; sync
 *   1      one stw; sync
 *   2      six stw; sync
 *   3      six stw; lwsync
 *
 * The main thread's lines are the first six lines of the buffer. Each
 * stw writes the word already there, the value V.
 *
 * The main thread runs at priority 1001 and the sibling at 2000, so the
 * two hold the PPE's two hardware threads.
 *
 * Payload: big-endian u64 words. Loop L = 4 * phase + loop:
 *   2L, 2L + 1     the loop's smallest and largest time-base delta of
 *                  REPS runs
 *   56 + L         the sibling's rounds while the loop's REPS runs ran
 *   84 + L         the time-base ticks those REPS runs took
 * Phase p:
 *   112 + 2p       the sibling's rounds while the main thread slept
 *   113 + 2p       the time-base ticks of that sleep
 *   126 + p        the sibling's create rc (all ones: none created)
 *   133 + p        its join rc (all ones: not joined)
 *   140 + p        its exit value (expected 0x5157)
 *   147 + p        1 when it reported it runs
 * Word 154: the sum of every loop's result (keeps each loop live).
 * Word 155: REPS. Word 156: 1 when every stored word is V after the
 * runs. Word 157: 0x5053534b ("PSSK"): the probe wrote every word.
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

#define PHASES  7
#define LOOPS   4
#define WORDS   158
#define PAYLOAD (WORDS * 8)
#define REPS    8
#define ITER    64
#define CHAIN   256
#define V       0x53544F52u
#define LINE    128u
#define BUF_BYTES 0x30000u
#define OTHER_OFFSET (0x20000u + 8u * LINE)

/* The sibling stops at the stop flag, or 10 s of time base after it
 * starts, whichever comes first. */
#define SIBLING_LIMIT_TB (79800000ull * 10ull)
/* The main thread waits at most 1 s for the sibling to start. */
#define START_WAIT_TB 79800000ull
/* The sleep the sibling's own rate is measured over. */
#define ALONE_US 50000

static volatile unsigned char out[PAYLOAD] __attribute__((aligned(128)));
static volatile unsigned char buf[BUF_BYTES] __attribute__((aligned(128)));
static volatile u64 sink;

static volatile unsigned int started;
static volatile unsigned int stop;
static volatile unsigned int kind;
static volatile u64 rounds;

#define EA(p) ((u64)(unsigned long)(const void *)(p))

#define STR2(x) #x
#define STR(x) STR2(x)

#define R2(x) x x
#define R4(x) R2(x) R2(x)
#define R8(x) R4(x) R4(x)

static struct cg_thread_param sibling_param __attribute__((aligned(8)));

CGOV_DEFINE_PUT(out)

static inline u64 sync_timebase(void)
{
    u64 tb;
    __asm__ volatile ("sync\n\tmftb %0" : "=r"(tb) : : "memory");
    return tb;
}

/* One sibling round: four passes of the loop and a bdnz. */
static void sibling_round(unsigned k, unsigned long x)
{
    unsigned long q, t = 0;
    switch (k) {
    case 1:
        __asm__ volatile (
            "li 14,4\n"
            "mtctr 14\n"
            "1:\n"
            R2("addi 17,17,1\n" "addi 18,18,1\n"
               "addi 19,19,1\n" "addi 20,20,1\n")
            "bdnz 1b\n"
            : : : "r14", "r17", "r18", "r19", "r20", "ctr");
        return;
    case 2:
        __asm__ volatile (
            "li 14,4\n"
            "mtctr 14\n"
            "1:\n"
            R4("sync\n")
            "bdnz 1b\n"
            : : : "r14", "ctr", "memory");
        return;
    case 3:
        __asm__ volatile (
            "li 14,4\n"
            "mtctr 14\n"
            "1:\n\t"
            ".set cgov_s,0\n\t"
            ".rept 6\n\t"
            "stw %2,cgov_s*128(%1)\n\t"
            ".set cgov_s,cgov_s+1\n\t"
            ".endr\n\t"
            "bdnz 1b\n\t"
            : "+b"(t)
            : "b"(x), "r"((unsigned long)V)
            : "r14", "ctr", "memory");
        sink += t;
        return;
    case 4:
        __asm__ volatile (
            "li 14,4\n"
            "mtctr 14\n"
            "1:\n\t"
            "mr %1,%2\n\t"
            ".rept 6\n\t"
            "dcbf 0,%1\n\t"
            "addi %1,%1,128\n\t"
            ".endr\n\t"
            "sync\n\t"
            "bdnz 1b\n\t"
            : "+b"(t), "=&b"(q)
            : "b"(x)
            : "r14", "ctr", "memory");
        sink += t;
        return;
    case 5:
        __asm__ volatile (
            "li 14,4\n"
            "mtctr 14\n"
            "1:\n\t"
            "mr %1,%2\n\t"
            ".rept 6\n\t"
            "dcbf 0,%1\n\t"
            "addi %1,%1,128\n\t"
            ".endr\n\t"
            ".set cgov_s,0\n\t"
            ".rept 6\n\t"
            "stw %3,cgov_s*128(%2)\n\t"
            ".set cgov_s,cgov_s+1\n\t"
            ".endr\n\t"
            "bdnz 1b\n\t"
            : "+b"(t), "=&b"(q)
            : "b"(x), "r"((unsigned long)V)
            : "r14", "ctr", "memory");
        sink += t;
        return;
    default:
        __asm__ volatile (
            "li 14,4\n"
            "mtctr 14\n"
            "1:\n\t"
            "mr %1,%2\n\t"
            ".rept 6\n\t"
            "dcbf 0,%1\n\t"
            "addi %1,%1,128\n\t"
            ".endr\n\t"
            "sync\n\t"
            ".set cgov_s,0\n\t"
            ".rept 6\n\t"
            "stw %3,cgov_s*128(%2)\n\t"
            ".set cgov_s,cgov_s+1\n\t"
            ".endr\n\t"
            "bdnz 1b\n\t"
            : "+b"(t), "=&b"(q)
            : "b"(x), "r"((unsigned long)V)
            : "r14", "ctr", "memory");
        sink += t;
        return;
    }
}

static void sibling_entry(void *arg)
{
    u64 start = timebase();
    unsigned k = kind;
    unsigned long x = EA(&buf[0]);
    (void)arg;
    x += OTHER_OFFSET;
    started = 1;
    while (!stop && timebase() - start < SIBLING_LIMIT_TB) {
        sibling_round(k, x);
        rounds = rounds + 1;
    }
    syscall1_noreturn(SYS_PPU_THREAD_EXIT, 0x5157);
    for (;;) { }
}

/* One timed loop: flush n lines from x, then n stores, BARRIER and the
 * chain. */
#define RUN_LOOP(name, n, barrier)                                      \
static u64 __attribute__((noinline))                                    \
name(unsigned long x, unsigned long v)                                  \
{                                                                       \
    unsigned long t = 0, p;                                             \
    u64 t0 = sync_timebase();                                           \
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
    return t0;                                                          \
}

RUN_LOOP(run0_sync, 0, "sync")
RUN_LOOP(run1_sync, 1, "sync")
RUN_LOOP(run6_sync, 6, "sync")
RUN_LOOP(run6_lwsync, 6, "lwsync")

static u64 run_loop(unsigned c, unsigned long x)
{
    switch (c) {
    case 0: return run0_sync(x, V);
    case 1: return run1_sync(x, V);
    case 2: return run6_sync(x, V);
    default: return run6_lwsync(x, V);
    }
}

/* Time loop `c` REPS times as loop `loop`, with the sibling's rounds
 * and the ticks the runs took. */
static void timed(unsigned loop, unsigned c)
{
    unsigned long x = EA(&buf[0]);
    u64 lo = ~0ull, hi = 0;
    u64 before = rounds;
    u64 t0 = timebase();
    unsigned r;
    run_loop(c, x);
    for (r = 0; r < REPS; r++) {
        u64 t = run_loop(c, x);
        if (t < lo)
            lo = t;
        if (t > hi)
            hi = t;
    }
    put(84 + loop, timebase() - t0);
    put(56 + loop, rounds - before);
    put(2 * loop, lo);
    put(2 * loop + 1, hi);
}

int main(void)
{
    unsigned i, p, c, held = 1;
    unsigned long x = EA(&buf[0]);

    for (i = 0; i < PAYLOAD; i++)
        out[i] = 0;
    /* Every word a store writes holds V already. */
    for (i = 0; i < 6; i++) {
        *(volatile unsigned int *)(x + i * LINE) = V;
        *(volatile unsigned int *)(x + OTHER_OFFSET + i * LINE) = V;
    }
    __sync_synchronize();

    for (p = 0; p < PHASES; p++) {
        unsigned long long tid = 0, retval = 0;
        s32 rc;
        put(126 + p, ~0ull);
        put(133 + p, ~0ull);
        if (p == 0) {
            for (c = 0; c < LOOPS; c++)
                timed(LOOPS * p + c, c);
            continue;
        }
        started = 0;
        stop = 0;
        rounds = 0;
        kind = p;
        rc = cgov_ppu_thread_create(
            &tid, make_thread_param(&sibling_param, (const void *)&sibling_entry),
            0, 0, LOWER_PRIORITY, 0x4000, THREAD_JOINABLE, 0);
        put(126 + p, (u64)(s64)rc);
        if (rc != 0)
            continue;
        {
            u64 t0 = timebase();
            u64 before;
            while (!started && timebase() - t0 < START_WAIT_TB) {
            }
            put(147 + p, started);
            before = rounds;
            t0 = timebase();
            syscall1_s32(SYS_TIMER_USLEEP, ALONE_US);
            put(113 + 2 * p, timebase() - t0);
            put(112 + 2 * p, rounds - before);
        }
        for (c = 0; c < LOOPS; c++)
            timed(LOOPS * p + c, c);
        stop = 1;
        put(133 + p, (u64)(s64)syscall2_s32(SYS_PPU_THREAD_JOIN, tid, (unsigned long)&retval));
        put(140 + p, retval);
    }
    for (i = 0; i < 6; i++) {
        held &= *(volatile unsigned int *)(x + i * LINE) == V;
        held &= *(volatile unsigned int *)(x + OTHER_OFFSET + i * LINE) == V;
    }
    put(154, sink);
    put(155, REPS);
    put(156, held);
    put(157, 0x5053534bull);

    cgov_write_frame(out, PAYLOAD);
    return 0;
}
