/* PPU probe: how a sync, an lwsync and a store burst of one PPE thread
 * wait for a sibling thread that runs `dcbf` of lines the L2 does not
 * hold, as the sibling's requests come closer together, and which
 * thread keeps the L2 when both stream misses, by which one started
 * first. Every run is recorded, with the sibling's rounds in it.
 *
 *   kind   sibling (one round: four passes of its loop, bdnz)
 *   1      dcbf of six lines, no addi between them
 *   2      dcbf of six lines, 4 dependent addi after each
 *   3      dcbf of six lines, 16 dependent addi after each
 *   4      dcbf of six lines, 64 dependent addi after each
 *   5      dcbf of six lines, then six stw to them, no barrier
 *
 * The sibling's lines are eight lines past 128 KB into the probe's
 * buffer, in L2 congruence classes the main thread's lines are not in.
 * A dcbf of kinds 1 to 4 misses the L2: the pass before flushed its
 * line, and no store writes it. A dcbf of kind 5 flushes the line the
 * pass before stored to.
 *
 *   loop   timed (ITER iterations, bdnz)
 *   0      256 dependent addi
 *   1      a sync, then 256 dependent addi
 *   2      an lwsync, then 256 dependent addi
 *   3      a sync, six stw, a sync, then 256 dependent addi
 *   4      dcbf of six lines, then six stw to them, no barrier
 *
 * The main thread's lines are the first six lines of the buffer, which
 * loops 3 and 4 store to. Each stw writes the word already there, V.
 *
 * Config C: 0 runs no sibling. C = 1 + 2 (kind - 1) + mode runs the
 * kind's sibling, started anew for each run and stopped at its end:
 *   mode 0  the sibling starts LEAD_TB time-base ticks before the main
 *           thread's loop
 *   mode 1  the main thread's loop starts LEAD_TB ticks before the
 *           sibling
 * The main thread's ticks count from its own start, so a mode 1 run
 * holds LEAD_TB ticks with no sibling. The sibling's ticks count from
 * its start to the round in which it saw the run end.
 *
 * Each loop runs once untimed, then REPS timed runs, under each config.
 * The main thread runs at priority 1001 and the sibling at 2000, so the
 * two hold the PPE's two hardware threads.
 *
 * Payload: big-endian u32 words. Run r of loop L under config C, at
 * word 3 (9 (5 C + L) + r):
 *   +0  the main thread's time base ticks
 *   +1  the sibling's rounds (0 under config 0)
 *   +2  the sibling's time base ticks (0 under config 0)
 * Kind k, at word 1485 + 6 (k - 1):
 *   +0, +1  the sibling's rounds and ticks while the main thread slept
 *   +2      the sibling's create rc (all ones: none created)
 *   +3      its join rc (all ones: not joined)
 *   +4      its exit value (expected 0x5157)
 *   +5      1 when it reported it runs
 * Word 1515: the runs whose sibling did not stop within 1 s of the run's
 * end. Word 1516: the low word of the sum of every loop's result (keeps
 * each loop live). Word 1517: REPS. Word 1518: ITER. Word 1519:
 * LEAD_TB. Word 1520: 1 when every stored word is V after the runs.
 * Word 1521: 0x50535043 ("PSPC"): the probe wrote every word.
 */

#include <string.h>

#include <sys/process.h>
#include <sys/thread.h>
#include <sys/tty.h>

#include "cgov_lv2.h"
#include "cgov_ppu.h"
#include "cgov_out.h"

#define MAIN_PRIORITY  1001
#define LOWER_PRIORITY 2000

SYS_PROCESS_PARAM(MAIN_PRIORITY, 0x10000)

#define KINDS   5
#define CONFIGS (1 + 2 * KINDS)
#define LOOPS   5
#define WORDS   1522
#define REPS    9
#define ITER    64
#define V       0x53544F52u
#define LINE    128u
#define BUF_BYTES 0x30000u
#define OTHER_OFFSET (0x20000u + 8u * LINE)
#define KIND_BASE 1485u

/* The lead one thread's start has over the other's in a run. */
#define LEAD_TB 40ull
/* The sibling ends after 10 s of time base with no run to start. */
#define IDLE_LIMIT_TB (79800000ull * 10ull)
/* The main thread waits at most 1 s for the sibling to start or stop. */
#define WAIT_TB 79800000ull
/* The sleep the sibling's own rate is measured over. */
#define ALONE_US 50000

static volatile unsigned int result[WORDS] __attribute__((aligned(128)));
static volatile unsigned char buf[BUF_BYTES] __attribute__((aligned(128)));
static volatile u64 sink;
static volatile u64 sibling_sink;

static volatile unsigned int started;
static volatile unsigned int quit;
static volatile unsigned int kind;
static volatile unsigned int seq;
static volatile unsigned int halt;
static volatile unsigned int done_seq;
static volatile u64 sibling_start_tb;
static volatile unsigned int run_rounds;
static volatile unsigned int run_ticks;

#define EA(p) ((u64)(unsigned long)(const void *)(p))

#define STR2(x) #x
#define STR(x) STR2(x)

static struct cg_thread_param sibling_param __attribute__((aligned(8)));

static inline u64 sync_timebase(void)
{
    u64 tb;
    __asm__ volatile ("sync\n\tmftb %0" : "=r"(tb) : : "memory");
    return tb;
}

#define FLUSH6_SPACED(K)                                                \
    "mr %1,%2\n\t"                                                      \
    ".rept 6\n\t"                                                       \
    "dcbf 0,%1\n\t"                                                     \
    "addi %1,%1,128\n\t"                                                \
    ".rept " STR(K) "\n\t"                                              \
    "addi %0,%0,1\n\t"                                                  \
    ".endr\n\t"                                                         \
    ".endr\n\t"

#define SIX_STW                                                         \
    ".set cgov_s,0\n\t"                                                 \
    ".rept 6\n\t"                                                       \
    "stw %3,cgov_s*128(%2)\n\t"                                         \
    ".set cgov_s,cgov_s+1\n\t"                                          \
    ".endr\n\t"

#define CHAIN256                                                        \
    ".rept 256\n\t"                                                     \
    "addi %0,%0,1\n\t"                                                  \
    ".endr\n\t"

/* The sibling's rounds of BODY until the main thread ends run S. */
#define PACE_FN(name, body)                                             \
static unsigned int __attribute__((noinline))                           \
name(unsigned int s, unsigned long x)                                   \
{                                                                       \
    unsigned long q, t = 0;                                             \
    unsigned int n = 0;                                                 \
    while (halt != s) {                                                 \
        __asm__ volatile (                                              \
            "li 14,4\n"                                                 \
            "mtctr 14\n"                                                \
            "1:\n\t"                                                    \
            body                                                        \
            "bdnz 1b\n\t"                                               \
            : "+b"(t), "=&b"(q)                                         \
            : "b"(x), "r"((unsigned long)V)                             \
            : "r14", "ctr", "memory");                                  \
        n++;                                                            \
    }                                                                   \
    sibling_sink += t;                                                  \
    return n;                                                           \
}

PACE_FN(pace_dcbf0, FLUSH6_SPACED(0))
PACE_FN(pace_dcbf4, FLUSH6_SPACED(4))
PACE_FN(pace_dcbf16, FLUSH6_SPACED(16))
PACE_FN(pace_dcbf64, FLUSH6_SPACED(64))
PACE_FN(pace_stream, FLUSH6_SPACED(0) SIX_STW)

static unsigned int pace(unsigned int k, unsigned int s, unsigned long x)
{
    switch (k) {
    case 1: return pace_dcbf0(s, x);
    case 2: return pace_dcbf4(s, x);
    case 3: return pace_dcbf16(s, x);
    case 4: return pace_dcbf64(s, x);
    default: return pace_stream(s, x);
    }
}

static void sibling_entry(void *arg)
{
    unsigned int k = kind;
    unsigned int last = 0;
    unsigned long x = EA(&buf[0]) + OTHER_OFFSET;
    (void)arg;
    started = 1;
    for (;;) {
        u64 idle = timebase();
        u64 at;
        unsigned int s;
        while (seq == last && !quit && timebase() - idle < IDLE_LIMIT_TB) {
        }
        if (quit || seq == last)
            break;
        s = seq;
        __asm__ volatile ("lwsync" : : : "memory");
        at = sibling_start_tb;
        while (timebase() < at) {
        }
        at = timebase();
        run_rounds = pace(k, s, x);
        run_ticks = (unsigned int)(timebase() - at);
        __sync_synchronize();
        done_seq = s;
        last = s;
    }
    syscall1_noreturn(SYS_PPU_THREAD_EXIT, 0x5157);
    for (;;) { }
}

/* One timed loop of BODY. */
#define RUN_LOOP(name, body)                                            \
static unsigned int __attribute__((noinline))                           \
name(unsigned long x)                                                   \
{                                                                       \
    unsigned long q, t = 0;                                             \
    u64 t0 = sync_timebase();                                           \
    __asm__ volatile ("mtctr %4\n"                                      \
                      ".p2align 5\n"                                    \
                      "1:\n\t"                                          \
                      body                                              \
                      "bdnz 1b"                                         \
                      : "+b"(t), "=&b"(q)                               \
                      : "b"(x), "r"((unsigned long)V),                  \
                        "r"((unsigned long)ITER)                        \
                      : "ctr", "memory");                               \
    t0 = sync_timebase() - t0;                                          \
    sink += t;                                                          \
    return (unsigned int)t0;                                            \
}

RUN_LOOP(run_chain, CHAIN256)
RUN_LOOP(run_sync, "sync\n\t" CHAIN256)
RUN_LOOP(run_lwsync, "lwsync\n\t" CHAIN256)
RUN_LOOP(run_store_burst, "sync\n\t" SIX_STW "sync\n\t" CHAIN256)
RUN_LOOP(run_stream, FLUSH6_SPACED(0) SIX_STW)

static unsigned int run_loop(unsigned int l, unsigned long x)
{
    switch (l) {
    case 0: return run_chain(x);
    case 1: return run_sync(x);
    case 2: return run_lwsync(x);
    case 3: return run_store_burst(x);
    default: return run_stream(x);
    }
}

static unsigned int next_seq;
static unsigned int unstopped;

/* Start the sibling's run at `sib_at` and return once it has stopped,
 * after `work` (the main thread's part) returns. */
static void open_run(u64 sib_at)
{
    halt = 0;
    sibling_start_tb = sib_at;
    __sync_synchronize();
    next_seq++;
    seq = next_seq;
    __sync_synchronize();
}

static void close_run(unsigned int *rounds, unsigned int *ticks)
{
    u64 t0 = timebase();
    halt = next_seq;
    while (done_seq != next_seq && timebase() - t0 < WAIT_TB) {
    }
    if (done_seq != next_seq) {
        unstopped++;
        *rounds = ~0u;
        *ticks = ~0u;
        return;
    }
    *rounds = run_rounds;
    *ticks = run_ticks;
}

/* One run of loop `l` under config `c`, recorded at `w` when w is not
 * all ones. */
static void one_run(unsigned int c, unsigned int l, unsigned long x, unsigned int w)
{
    unsigned int t, rounds = 0, ticks = 0;
    if (c == 0) {
        t = run_loop(l, x);
    } else {
        u64 now = timebase();
        u64 main_at = now;
        if ((c - 1) % 2 == 0) {
            open_run(now);
            main_at = now + LEAD_TB;
        } else {
            open_run(now + LEAD_TB);
        }
        while (timebase() < main_at) {
        }
        t = run_loop(l, x);
        close_run(&rounds, &ticks);
    }
    if (w != ~0u) {
        result[w] = t;
        result[w + 1] = rounds;
        result[w + 2] = ticks;
    }
}

static void config_runs(unsigned int c, unsigned long x)
{
    unsigned int l, r;
    for (l = 0; l < LOOPS; l++) {
        one_run(c, l, x, ~0u);
        for (r = 0; r < REPS; r++)
            one_run(c, l, x, 3 * (9 * (5 * c + l) + r));
    }
}

int main(void)
{
    unsigned int i, k, held = 1;
    unsigned long x = EA(&buf[0]);

    memset((void *)result, 0, sizeof(result));
    /* Every word a store writes holds V already. */
    for (i = 0; i < 6; i++) {
        *(volatile unsigned int *)(x + i * LINE) = V;
        *(volatile unsigned int *)(x + OTHER_OFFSET + i * LINE) = V;
    }
    __sync_synchronize();

    config_runs(0, x);
    for (k = 1; k <= KINDS; k++) {
        unsigned long long tid = 0, retval = 0;
        unsigned int base = KIND_BASE + 6 * (k - 1);
        s32 rc;
        result[base + 2] = ~0u;
        result[base + 3] = ~0u;
        started = 0;
        quit = 0;
        seq = 0;
        done_seq = 0;
        halt = 0;
        next_seq = 0;
        kind = k;
        __sync_synchronize();
        rc = cgov_ppu_thread_create(
            &tid, make_thread_param(&sibling_param, (const void *)&sibling_entry),
            0, 0, LOWER_PRIORITY, 0x4000, THREAD_JOINABLE, 0);
        result[base + 2] = (unsigned int)rc;
        if (rc != 0)
            continue;
        {
            u64 t0 = timebase();
            unsigned int rounds, ticks;
            while (!started && timebase() - t0 < WAIT_TB) {
            }
            result[base + 5] = started;
            open_run(timebase());
            syscall1_s32(SYS_TIMER_USLEEP, ALONE_US);
            close_run(&rounds, &ticks);
            result[base] = rounds;
            result[base + 1] = ticks;
        }
        config_runs(1 + 2 * (k - 1), x);
        config_runs(2 + 2 * (k - 1), x);
        quit = 1;
        __sync_synchronize();
        result[base + 3] = (unsigned int)syscall2_s32(SYS_PPU_THREAD_JOIN, tid,
                                                      (unsigned long)&retval);
        result[base + 4] = (unsigned int)retval;
    }
    for (i = 0; i < 6; i++) {
        held &= *(volatile unsigned int *)(x + i * LINE) == V;
        held &= *(volatile unsigned int *)(x + OTHER_OFFSET + i * LINE) == V;
    }
    result[1515] = unstopped;
    result[1516] = (unsigned int)sink;
    result[1517] = REPS;
    result[1518] = ITER;
    result[1519] = (unsigned int)LEAD_TB;
    result[1520] = held;
    result[1521] = 0x50535043u;
    cgov_write_frame(result, sizeof(result));
    return 0;
}
