/* PPU probe: whether the limit on the L2 read-and-claim machines that
 * touches use counts the touches of both PPE threads together. Each
 * phase starts one sibling running one loop, measures the sibling's rate
 * while the main thread sleeps, then times four loops on the main thread
 * beside it. Phase 0 runs no sibling.
 *
 *   phase  sibling (one round: four passes, bdnz)
 *   0      none
 *   1      independent addi
 *   2      a pass of 8 touches of memory lines, one line in each of 8
 *          consecutive L2 congruence classes that no main-thread line
 *          is in
 *   3      the same, the lines in the classes of the main thread's 8
 *          touches
 *
 * Every timed loop runs ITER passes (bdnz). A pass takes the next 64 KB
 * group of the main ring, touches its first N lines with dcbt (one in
 * each of L2 classes 0 to N - 1 of the group), loads the line in class
 * 16 when it loads, adds the loaded doubleword (0) to the chain and runs
 * W, a dependent multiply chain:
 *
 *   loop  pass
 *   0     1 touch, the load, W
 *   1     8 touches, the load, W
 *   2     8 touches, W
 *   3     the load, W
 *
 *   G   = rlwinm 26,27,16,10,15; add 26,26,28; addi 27,27,1; mr 25,26
 *   T(n)= n x (dcbt 0,26; addi 26,26,128)
 *   L   = ld 11,2048(25); add 12,12,11
 *   W   = 80 x mulld 12,12,15 (r15 holds 1)
 *
 * The rings: the main ring and the sibling ring are each 64 groups of
 * 64 KB, 64 KB aligned. The L2 has 512 sets of 128-byte lines, so a
 * line's class is its offset in its group over 128. A line comes back
 * after 64 passes of its ring, and its L2 set takes 63 other lines of
 * that ring between, so every touch and every load reaches memory. The
 * main ring's pass counter carries over from run to run. The phase 2
 * sibling touches classes 256 to 263 of its groups, the phase 3 sibling
 * classes 0 to 7.
 *
 * The main thread runs at priority 1001 and the sibling at 2000, so the
 * two hold the PPE's two hardware threads.
 *
 * Payload: big-endian u64 words. Loop L = 4 * phase + loop:
 *   2L, 2L + 1     the loop's smallest and largest time-base delta of
 *                  REPS runs
 *   32 + L         the sibling's rounds while the loop's REPS runs ran
 *   48 + L         the time-base ticks those REPS runs took
 * Phase p:
 *   64 + 2p        the sibling's rounds while the main thread slept
 *   65 + 2p        the time-base ticks of that sleep
 *   72 + p         the sibling's create rc (all ones: none created)
 *   76 + p         its join rc (all ones: not joined)
 *   80 + p         its exit value (expected 0x5157)
 *   84 + p         1 when it reported it runs
 * Word 88: the sum of every loop's chain (keeps each loop live).
 * Word 89: REPS. Word 90: log2 of ITER. Word 91: the low 16 bits of
 * both rings' addresses, ORed (0).
 * Word 92: 0x50545342 ("PTSB"): the probe wrote every word.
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

#define PHASES    4
#define LOOPS     4
#define WORDS     93
#define PAYLOAD   (WORDS * 8)
#define REPS      8
#define ITER_LOG2 8
#define RING      (64u * 65536u)
#define OTHER_CLASSES 0x8000u

/* The sibling stops at the stop flag, or 10 s of time base after it
 * starts, whichever comes first. */
#define SIBLING_LIMIT_TB (79800000ull * 10ull)
/* The main thread waits at most 1 s for the sibling to start. */
#define START_WAIT_TB 79800000ull
/* The sleep the sibling's own rate is measured over. */
#define ALONE_US 50000

static volatile unsigned char out[PAYLOAD] __attribute__((aligned(128)));
static unsigned char main_ring[RING] __attribute__((aligned(65536)));
static unsigned char sibling_ring[RING] __attribute__((aligned(65536)));
static volatile u64 sink;
static u64 k_main;

static volatile unsigned int started;
static volatile unsigned int stop;
static volatile unsigned int kind;
static volatile u64 rounds;

#define EA(p) ((u64)(unsigned long)(const void *)(p))

static struct cg_thread_param sibling_param __attribute__((aligned(8)));

CGOV_DEFINE_PUT(out)

/* dcbt 0,r26 */
#define DCBT ".long 0x7c00d22c\n"
#define G  "rlwinm 26,27,16,10,15\n" "add 26,26,28\n" "addi 27,27,1\n" \
           "mr 25,26\n"
#define T(n) ".rept " #n "\n" DCBT "addi 26,26,128\n" ".endr\n"
#define L  "ld 11,2048(25)\n" "add 12,12,11\n"
#define W  ".rept 80\n" "mulld 12,12,15\n" ".endr\n"

/* One sibling round: four passes and a bdnz. */
static void sibling_round(unsigned k, u64 *counter, u64 base)
{
    if (k == 1) {
        __asm__ volatile (
            "li 14,4\n"
            "mtctr 14\n"
            "1:\n"
            "addi 17,17,1\n" "addi 18,18,1\n"
            "addi 19,19,1\n" "addi 20,20,1\n"
            "bdnz 1b\n"
            : : : "r14", "r17", "r18", "r19", "r20", "ctr");
        return;
    }
    {
        register u64 kk __asm__("27") = *counter;
        register u64 b __asm__("28") = base;
        __asm__ volatile (
            "li 14,4\n"
            "mtctr 14\n"
            ".p2align 5\n"
            "1:\n"
            G T(8)
            "bdnz 1b\n"
            : "+r"(kk)
            : "r"(b)
            : "r14", "r25", "r26", "ctr", "memory");
        *counter = kk;
    }
}

static void sibling_entry(void *arg)
{
    u64 start = timebase();
    unsigned k = kind;
    u64 counter = 0;
    u64 base = EA(sibling_ring);
    (void)arg;
    if (k == 2)
        base += OTHER_CLASSES;
    started = 1;
    while (!stop && timebase() - start < SIBLING_LIMIT_TB) {
        sibling_round(k, &counter, base);
        rounds = rounds + 1;
    }
    syscall1_noreturn(SYS_PPU_THREAD_EXIT, 0x5157);
    for (;;) { }
}

#define PROBE(name, body)                                          \
    static u64 __attribute__((noinline)) name(u64 n)               \
    {                                                              \
        register u64 p __asm__("12") = 1;                          \
        register u64 one __asm__("15") = 1;                        \
        register u64 k __asm__("27") = k_main;                     \
        register u64 base __asm__("28") = EA(main_ring);           \
        u64 t0 = timebase();                                       \
        __asm__ volatile (                                         \
            "mtctr %[n]\n" ".p2align 5\n" "1:\n"                   \
            body                                                   \
            "bdnz 1b\n"                                            \
            : "+r"(p), "+r"(k)                                     \
            : [n] "r"(n), "r"(one), "r"(base)                      \
            : "r11", "r25", "r26", "ctr", "memory");               \
        t0 = timebase() - t0;                                      \
        k_main = k;                                                \
        sink += p;                                                 \
        return t0;                                                 \
    }

PROBE(loop_0, G T(1) L W)
PROBE(loop_1, G T(8) L W)
PROBE(loop_2, G T(8) W)
PROBE(loop_3, G L W)

static u64 run_loop(unsigned c)
{
    const u64 n = 1ull << ITER_LOG2;
    switch (c) {
    case 0: return loop_0(n);
    case 1: return loop_1(n);
    case 2: return loop_2(n);
    default: return loop_3(n);
    }
}

/* Time loop `c` REPS times as loop `loop`, with the sibling's rounds
 * and the ticks the runs took. */
static void timed(unsigned loop, unsigned c)
{
    u64 lo = ~0ull, hi = 0;
    u64 before = rounds;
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
    put(48 + loop, timebase() - t0);
    put(32 + loop, rounds - before);
    put(2 * loop, lo);
    put(2 * loop + 1, hi);
}

int main(void)
{
    unsigned i, p, c;

    for (i = 0; i < PAYLOAD; i++)
        out[i] = 0;

    for (p = 0; p < PHASES; p++) {
        unsigned long long tid = 0, retval = 0;
        s32 rc;
        put(72 + p, ~0ull);
        put(76 + p, ~0ull);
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
        put(72 + p, (u64)(s64)rc);
        if (rc != 0)
            continue;
        {
            u64 t0 = timebase();
            u64 before;
            while (!started && timebase() - t0 < START_WAIT_TB) {
            }
            put(84 + p, started);
            before = rounds;
            t0 = timebase();
            syscall1_s32(SYS_TIMER_USLEEP, ALONE_US);
            put(65 + 2 * p, timebase() - t0);
            put(64 + 2 * p, rounds - before);
        }
        for (c = 0; c < LOOPS; c++)
            timed(LOOPS * p + c, c);
        stop = 1;
        put(76 + p, (u64)(s64)syscall2_s32(SYS_PPU_THREAD_JOIN, tid, (unsigned long)&retval));
        put(80 + p, retval);
    }
    put(88, sink);
    put(89, REPS);
    put(90, ITER_LOG2);
    put(91, (EA(main_ring) | EA(sibling_ring)) & 0xFFFFull);
    put(92, 0x50545342ull);

    cgov_write_frame(out, PAYLOAD);
    return 0;
}
