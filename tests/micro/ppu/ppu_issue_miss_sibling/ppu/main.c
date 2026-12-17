/* PPU probe: whether a sibling PPE hardware thread slows the other
 * thread's L2 misses by the read-and-claim machines its own misses keep,
 * or by its own sync. Each phase starts one sibling running one loop,
 * measures the sibling's rate while the main thread sleeps, then times
 * six loops on the main thread beside it. Phase 0 runs no sibling.
 *
 *   phase  sibling (one round: four passes of its loop, bdnz)
 *   0      none
 *   1      four independent addi
 *   2      dcbf of six lines, then a sync
 *   3      dcbf of six lines, then 256 dependent addi, no sync
 *   4      a sync, then 256 dependent addi
 *   5      dcbf of six lines, a sync, then 256 dependent addi
 *   6      dcbf of six lines, a sync, then six stw to them
 *   7      dcbf of six lines, six stw to them, then 256 dependent
 *          addi, no sync
 *   8      dcbf of six lines, then six stw to them, no sync
 *
 * The sibling's lines are eight lines past 128 KB into the probe's
 * buffer, in L2 congruence classes the main thread's lines are not in.
 * A dcbf of phases 2, 3 and 5 misses the L2: the pass before flushed its
 * line. A dcbf of phases 6 to 8 flushes the line the pass before stored
 * to.
 *
 *   loop   timed (ITER iterations, bdnz)
 *   0      256 dependent addi
 *   1      a sync, then 256 dependent addi
 *   2      dcbf of six lines, a sync, then 256 dependent addi
 *   3      dcbf of six lines, a sync, six stw to them, a sync, then
 *          256 dependent addi
 *   4      the same with an lwsync in place of the second sync
 *   5      dcbf of six lines, then six stw to them, no barrier
 *
 * The main thread's lines are the first six lines of the buffer. Each
 * stw writes the word already there, the value V.
 *
 * The main thread runs at priority 1001 and the sibling at 2000, so the
 * two hold the PPE's two hardware threads.
 *
 * Payload: big-endian u64 words. Loop L = 6 * phase + loop:
 *   2L, 2L + 1     the loop's smallest and largest time-base delta of
 *                  REPS runs
 *   108 + L        the sibling's rounds while the loop's runs ran
 *   162 + L        the time-base ticks those runs took (REPS + 1 runs:
 *                  one warms the loop)
 * Phase p:
 *   216 + 2p       the sibling's rounds while the main thread slept
 *   217 + 2p       the time-base ticks of that sleep
 *   234 + p        the sibling's create rc (all ones: none created)
 *   243 + p        its join rc (all ones: not joined)
 *   252 + p        its exit value (expected 0x5157)
 *   261 + p        1 when it reported it runs
 * Word 270: the sum of every loop's result (keeps each loop live).
 * Word 271: REPS. Word 272: 1 when every stored word is V after the
 * runs. Word 273: 0x504d5342 ("PMSB"): the probe wrote every word.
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

#define PHASES  9
#define LOOPS   6
#define WORDS   274
#define PAYLOAD (WORDS * 8)
#define REPS    9
#define ITER    64
#define V       0x53544F52u
#define LINE    128u
#define BUF_BYTES 0x30000u
#define OTHER_OFFSET (0x20000u + 8u * LINE)

#define W_ROUNDS  108
#define W_TICKS   162
#define W_ALONE   216
#define W_CREATE  234
#define W_JOIN    243
#define W_EXIT    252
#define W_STARTED 261
#define W_SUM     270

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

static struct cg_thread_param sibling_param __attribute__((aligned(8)));

CGOV_DEFINE_PUT(out)

static inline u64 sync_timebase(void)
{
    u64 tb;
    __asm__ volatile ("sync\n\tmftb %0" : "=r"(tb) : : "memory");
    return tb;
}

/* Six dcbf from the line in operand X, through scratch operand Q. */
#define FLUSH6(Q, X)                                                    \
    "mr " Q "," X "\n\t"                                                \
    ".rept 6\n\t"                                                       \
    "dcbf 0," Q "\n\t"                                                  \
    "addi " Q "," Q ",128\n\t"                                          \
    ".endr\n\t"

/* Six stw of operand R, one to each line from operand X. */
#define STW6(R, X)                                                      \
    ".set cgov_s,0\n\t"                                                 \
    ".rept 6\n\t"                                                       \
    "stw " R ",cgov_s*128(" X ")\n\t"                                   \
    ".set cgov_s,cgov_s+1\n\t"                                          \
    ".endr\n\t"

/* 256 dependent addi on operand T. */
#define CHAIN256(T)                                                     \
    ".rept 256\n\t"                                                     \
    "addi " T "," T ",1\n\t"                                            \
    ".endr\n\t"

/* Four passes of BODY, which may use %0 (a chain), %1 (scratch), %2
 * (the sibling's lines) and %3 (V). */
#define SIBLING_PASS(BODY)                                              \
    __asm__ volatile (                                                  \
        "li 14,4\n"                                                     \
        "mtctr 14\n"                                                    \
        "1:\n\t"                                                        \
        BODY                                                            \
        "bdnz 1b\n\t"                                                   \
        : "+b"(t), "=&b"(q)                                             \
        : "b"(x), "r"((unsigned long)V)                                 \
        : "r14", "ctr", "memory")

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
        SIBLING_PASS(FLUSH6("%1", "%2") "sync\n\t");
        break;
    case 3:
        SIBLING_PASS(FLUSH6("%1", "%2") CHAIN256("%0"));
        break;
    case 4:
        SIBLING_PASS("sync\n\t" CHAIN256("%0"));
        break;
    case 5:
        SIBLING_PASS(FLUSH6("%1", "%2") "sync\n\t" CHAIN256("%0"));
        break;
    case 6:
        SIBLING_PASS(FLUSH6("%1", "%2") "sync\n\t" STW6("%3", "%2"));
        break;
    case 7:
        SIBLING_PASS(FLUSH6("%1", "%2") STW6("%3", "%2") CHAIN256("%0"));
        break;
    default:
        SIBLING_PASS(FLUSH6("%1", "%2") STW6("%3", "%2"));
        break;
    }
    sink += t;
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

/* One timed loop of BODY, which may use %0 (the chain), %1 (the main
 * thread's lines), %2 (scratch) and %3 (V). */
#define RUN_LOOP(name, body)                                            \
static u64 __attribute__((noinline))                                    \
name(unsigned long x, unsigned long v)                                  \
{                                                                       \
    unsigned long t = 0, p;                                             \
    u64 t0 = sync_timebase();                                           \
    __asm__ volatile ("mtctr %4\n"                                      \
                      ".p2align 5\n"                                    \
                      "1:\n\t"                                          \
                      body                                              \
                      "bdnz 1b"                                         \
                      : "+b"(t), "+b"(x), "=&b"(p)                      \
                      : "r"(v), "r"((unsigned long)ITER)                \
                      : "ctr", "memory");                               \
    t0 = sync_timebase() - t0;                                          \
    sink += t;                                                          \
    return t0;                                                          \
}

RUN_LOOP(run_chain, CHAIN256("%0"))
RUN_LOOP(run_sync, "sync\n\t" CHAIN256("%0"))
RUN_LOOP(run_flush_sync, FLUSH6("%2", "%1") "sync\n\t" CHAIN256("%0"))
RUN_LOOP(run_store_sync,
         FLUSH6("%2", "%1") "sync\n\t" STW6("%3", "%1") "sync\n\t"
         CHAIN256("%0"))
RUN_LOOP(run_store_lwsync,
         FLUSH6("%2", "%1") "sync\n\t" STW6("%3", "%1") "lwsync\n\t"
         CHAIN256("%0"))
RUN_LOOP(run_flush_store, FLUSH6("%2", "%1") STW6("%3", "%1"))

static u64 run_loop(unsigned c, unsigned long x)
{
    switch (c) {
    case 0: return run_chain(x, V);
    case 1: return run_sync(x, V);
    case 2: return run_flush_sync(x, V);
    case 3: return run_store_sync(x, V);
    case 4: return run_store_lwsync(x, V);
    default: return run_flush_store(x, V);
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
    put(W_TICKS + loop, timebase() - t0);
    put(W_ROUNDS + loop, rounds - before);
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
        put(W_CREATE + p, ~0ull);
        put(W_JOIN + p, ~0ull);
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
        put(W_CREATE + p, (u64)(s64)rc);
        if (rc != 0)
            continue;
        {
            u64 t0 = timebase();
            u64 before;
            while (!started && timebase() - t0 < START_WAIT_TB) {
            }
            put(W_STARTED + p, started);
            before = rounds;
            t0 = timebase();
            syscall1_s32(SYS_TIMER_USLEEP, ALONE_US);
            put(W_ALONE + 1 + 2 * p, timebase() - t0);
            put(W_ALONE + 2 * p, rounds - before);
        }
        for (c = 0; c < LOOPS; c++)
            timed(LOOPS * p + c, c);
        stop = 1;
        put(W_JOIN + p, (u64)(s64)syscall2_s32(SYS_PPU_THREAD_JOIN, tid, (unsigned long)&retval));
        put(W_EXIT + p, retval);
    }
    for (i = 0; i < 6; i++) {
        held &= *(volatile unsigned int *)(x + i * LINE) == V;
        held &= *(volatile unsigned int *)(x + OTHER_OFFSET + i * LINE) == V;
    }
    put(W_SUM, sink);
    put(W_SUM + 1, REPS);
    put(W_SUM + 2, held);
    put(W_SUM + 3, 0x504d5342ull);

    cgov_write_frame(out, PAYLOAD);
    return 0;
}
