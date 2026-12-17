/* PPU probe: whether a store miss that waits for the sibling thread's
 * store miss in its L2 congruence class holds the L2 store queue, and
 * whether the sibling's own wait for a store in its class holds this
 * thread's stores. Each phase starts one sibling running one loop,
 * measures the sibling's rate while the main thread sleeps, then times
 * four loops of stores on the main thread beside it. Phase 0 runs no
 * sibling.
 *
 *   phase  sibling (one round: four passes, bdnz)
 *   0      none
 *   1      independent addi
 *   2      flush three lines with dcbf and a sync, then one stw to each,
 *          with no sync after them; the three lines in class a, the L2
 *          class of the main thread's line A
 *   3      the same, the three lines in one class that no main-thread
 *          line is in
 *   4      the same, the three lines in three classes that no
 *          main-thread line is in
 *
 * X is the first line of the probe's buffer. The L2 has 512 sets of
 * 128-byte lines, so lines 64 KB apart share one L2 congruence class:
 *   A  = X             A' = X + 0x10000   (class a)
 *   C  = X + 0x100                        (class a + 2)
 * The phase 2 sibling's lines are X + 0x20000, X + 0x30000 and
 * X + 0x40000 (class a); the phase 3 sibling's are 0x800 past those
 * (class a + 16); the phase 4 sibling's are X + 0x20800, X + 0x20880
 * and X + 0x20900 (classes a + 16 to a + 18).
 *
 *   loop   timed (ITER iterations, bdnz); each flushes its lines with
 *          dcbf and a sync, runs its stw to each, a sync, then CHAIN
 *          dependent addi
 *   0      A
 *   1      A, C
 *   2      A, A', C
 *   3      C
 *
 * Each stw writes the word already there, the value V.
 *
 * The main thread runs at priority 1001 and the sibling at 2000, so the
 * two hold the PPE's two hardware threads.
 *
 * Payload: big-endian u64 words. Loop L = 4 * phase + loop:
 *   2L, 2L + 1     the loop's smallest and largest time-base delta of
 *                  REPS runs
 *   40 + L         the sibling's rounds while the loop's REPS runs ran
 *   60 + L         the time-base ticks those REPS runs took
 * Phase p:
 *   80 + 2p        the sibling's rounds while the main thread slept
 *   81 + 2p        the time-base ticks of that sleep
 *   90 + p         the sibling's create rc (all ones: none created)
 *   95 + p         its join rc (all ones: not joined)
 *   100 + p        its exit value (expected 0x5157)
 *   105 + p        1 when it reported it runs
 * Word 110: the sum of every loop's chain (keeps each loop live).
 * Word 111: REPS. Word 112: 1 when every stored word is V after the
 * runs. Word 113: 0x50534353 ("PSCS"): the probe wrote every word.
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

#define PHASES  5
#define LOOPS   4
#define WORDS   114
#define PAYLOAD (WORDS * 8)
#define REPS    8
#define ITER    64
#define CHAIN   256
#define V       0x53544F52u
#define LINE    128u
#define BUF_BYTES 0x51000u
#define A_OFF       0x0u
#define A2_OFF      0x10000u
#define C_OFF       0x100u
#define SIB_OFF     0x20000u
#define SIB_OTHER   0x800u
#define CLASS_STEP  0x10000u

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

static struct cg_thread_param sibling_param __attribute__((aligned(8)));

CGOV_DEFINE_PUT(out)

static inline u64 sync_timebase(void)
{
    u64 tb;
    __asm__ volatile ("sync\n\tmftb %0" : "=r"(tb) : : "memory");
    return tb;
}

/* One sibling round: four passes of the loop and a bdnz. Its lines are
 * r9, r9 + r11 and r9 + 2 * r11. */
static void sibling_round(unsigned k, u64 x, u64 stride)
{
    if (k == 1) {
        __asm__ volatile (
            "li 14,4\n"
            "mtctr 14\n"
            "1:\n"
            "addi 17,17,1\n" "addi 18,18,1\n"
            "addi 19,19,1\n" "addi 20,20,1\n"
            "addi 17,17,1\n" "addi 18,18,1\n"
            "addi 19,19,1\n" "addi 20,20,1\n"
            "bdnz 1b\n"
            : : : "r14", "r17", "r18", "r19", "r20", "ctr");
        return;
    }
    {
        register u64 rx __asm__("9") = x;
        register u64 rs __asm__("11") = stride;
        register u64 rv __asm__("6") = V;
        __asm__ volatile (
            "li 14,4\n"
            "mtctr 14\n"
            ".p2align 5\n"
            "1:\n"
            "mr 12,9\n"
            ".rept 3\n"
            "dcbf 0,12\n"
            "add 12,12,11\n"
            ".endr\n"
            "sync\n"
            "mr 12,9\n"
            ".rept 3\n"
            "stw 6,0(12)\n"
            "add 12,12,11\n"
            ".endr\n"
            "bdnz 1b\n"
            :
            : "r"(rx), "r"(rs), "r"(rv)
            : "r12", "r14", "ctr", "memory");
    }
}

static void sibling_entry(void *arg)
{
    u64 start = timebase();
    unsigned k = kind;
    u64 x = EA(&buf[0]) + SIB_OFF;
    u64 stride = CLASS_STEP;
    (void)arg;
    if (k == 3)
        x += SIB_OTHER;
    else if (k == 4) {
        x += SIB_OTHER;
        stride = LINE;
    }
    started = 1;
    while (!stop && timebase() - start < SIBLING_LIMIT_TB) {
        sibling_round(k, x, stride);
        rounds = rounds + 1;
    }
    syscall1_noreturn(SYS_PPU_THREAD_EXIT, 0x5157);
    for (;;) { }
}

/* One timed loop: FLUSH, a sync, STORE, a sync and the chain. The lines
 * are A in r8, A' in r7 and C in r5; V is in r4. */
#define RUN_LOOP(name, flush, store)                                    \
static u64 __attribute__((noinline))                                    \
name(u64 x)                                                             \
{                                                                       \
    register u64 t __asm__("9") = 0;                                    \
    register u64 a __asm__("8") = x + A_OFF;                            \
    register u64 a2 __asm__("7") = x + A2_OFF;                          \
    register u64 c __asm__("5") = x + C_OFF;                            \
    register u64 v __asm__("4") = V;                                    \
    register u64 n __asm__("10") = ITER;                                \
    u64 t0 = sync_timebase();                                           \
    __asm__ volatile ("mtctr %[n]\n"                                    \
                      ".p2align 5\n"                                    \
                      "1:\n\t"                                          \
                      flush                                             \
                      "sync\n\t"                                        \
                      store                                             \
                      "sync\n\t"                                        \
                      ".rept " STR(CHAIN) "\n\t"                        \
                      "addi 9,9,1\n\t"                                  \
                      ".endr\n\t"                                       \
                      "bdnz 1b"                                         \
                      : "+r"(t)                                         \
                      : "r"(a), "r"(a2), "r"(c), "r"(v), [n] "r"(n)     \
                      : "ctr", "memory");                               \
    t0 = sync_timebase() - t0;                                          \
    sink += t;                                                          \
    return t0;                                                          \
}

RUN_LOOP(run_a, "dcbf 0,8\n\t", "stw 4,0(8)\n\t")
RUN_LOOP(run_ac, "dcbf 0,8\n\tdcbf 0,5\n\t", "stw 4,0(8)\n\tstw 4,0(5)\n\t")
RUN_LOOP(run_aac, "dcbf 0,8\n\tdcbf 0,7\n\tdcbf 0,5\n\t",
         "stw 4,0(8)\n\tstw 4,0(7)\n\tstw 4,0(5)\n\t")
RUN_LOOP(run_c, "dcbf 0,5\n\t", "stw 4,0(5)\n\t")

static u64 run_loop(unsigned c, u64 x)
{
    switch (c) {
    case 0: return run_a(x);
    case 1: return run_ac(x);
    case 2: return run_aac(x);
    default: return run_c(x);
    }
}

/* Time loop `c` REPS times as loop `loop`, with the sibling's rounds
 * and the ticks the runs took. */
static void timed(unsigned loop, unsigned c)
{
    u64 x = EA(&buf[0]);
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
    put(60 + loop, timebase() - t0);
    put(40 + loop, rounds - before);
    put(2 * loop, lo);
    put(2 * loop + 1, hi);
}

/* The offsets from X of every line a store writes. */
static const u64 offsets[] = {
    A_OFF, A2_OFF, C_OFF,
    SIB_OFF, SIB_OFF + CLASS_STEP, SIB_OFF + 2 * CLASS_STEP,
    SIB_OFF + SIB_OTHER, SIB_OFF + SIB_OTHER + CLASS_STEP,
    SIB_OFF + SIB_OTHER + 2 * CLASS_STEP,
    SIB_OFF + SIB_OTHER + LINE, SIB_OFF + SIB_OTHER + 2 * LINE,
};
#define OFFSETS (sizeof(offsets) / sizeof(offsets[0]))

int main(void)
{
    unsigned i, p, c, held = 1;
    u64 x = EA(&buf[0]);

    for (i = 0; i < PAYLOAD; i++)
        out[i] = 0;
    /* Every word a store writes holds V already. */
    for (i = 0; i < OFFSETS; i++)
        *(volatile unsigned int *)(x + offsets[i]) = V;
    __sync_synchronize();

    for (p = 0; p < PHASES; p++) {
        unsigned long long tid = 0, retval = 0;
        s32 rc;
        put(90 + p, ~0ull);
        put(95 + p, ~0ull);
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
        put(90 + p, (u64)(s64)rc);
        if (rc != 0)
            continue;
        {
            u64 t0 = timebase();
            u64 before;
            while (!started && timebase() - t0 < START_WAIT_TB) {
            }
            put(105 + p, started);
            before = rounds;
            t0 = timebase();
            syscall1_s32(SYS_TIMER_USLEEP, ALONE_US);
            put(81 + 2 * p, timebase() - t0);
            put(80 + 2 * p, rounds - before);
        }
        for (c = 0; c < LOOPS; c++)
            timed(LOOPS * p + c, c);
        stop = 1;
        put(95 + p, (u64)(s64)syscall2_s32(SYS_PPU_THREAD_JOIN, tid, (unsigned long)&retval));
        put(100 + p, retval);
    }
    for (i = 0; i < OFFSETS; i++)
        held &= *(volatile unsigned int *)(x + offsets[i]) == V;
    put(110, sink);
    put(111, REPS);
    put(112, held);
    put(113, 0x50534353ull);

    cgov_write_frame(out, PAYLOAD);
    return 0;
}
