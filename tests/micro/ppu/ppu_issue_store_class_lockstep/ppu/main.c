/* PPU probe: whether a store miss that waits for the sibling thread's
 * store miss in its L2 congruence class holds the L2 store queue, timed
 * in lock step so the sibling's store starts at the same point of every
 * iteration.
 *
 * Each iteration of a loop:
 *   1. the main thread flushes every line a store writes with dcbf, and
 *      runs a sync;
 *   2. it names the sibling's line for this iteration (none, or one line)
 *      and stores the iteration's number to GO;
 *   3. the sibling, spinning on GO, sees the number, runs one stw to its
 *      line when it has one, then stores the number to FLAG;
 *   4. the main thread, spinning on FLAG, sees the number, reads the time
 *      base, runs its stores, a sync, and reads the time base again.
 * The loop's time is the sum of the deltas of step 4 over ITER
 * iterations. No other work of the sibling runs while the main thread
 * times its stores: the sibling spins on loads of GO.
 *
 * X is the first line of the probe's buffer. The L2 has 512 sets of
 * 128-byte lines, so lines 64 KB apart share one L2 congruence class:
 *   A  = X             A' = X + 0x10000   S = X + 0x20000   (class a)
 *   B  = X + 0x80                                           (class a + 1)
 *   C  = X + 0x100                                          (class a + 2)
 *   T  = X + 0x20800                                        (class a + 16)
 * GO, FLAG and SIB, the sibling's line, are X + 0x1000, X + 0x1080 and
 * X + 0x1100 (classes a + 32 to a + 34). STOP is X + 0x1180.
 *
 *   sibling mode s   the sibling's line
 *   0                none: it stores FLAG alone
 *   1                S, in A's class
 *   2                T, in a class no main-thread line is in
 *
 *   store set m      the main thread's stores in step 4
 *   0                A
 *   1                A, C
 *   2                C
 *   3                A', A
 *   4                A', A, C
 *   5                A, B
 *   6                A', A, B
 *
 * Loop L = 7 * s + m. Each stw writes the word already there, the value V.
 *
 * The main thread runs at priority 1001 and the sibling at 2000, so the
 * two hold the PPE's two hardware threads.
 *
 * Payload: big-endian u64 words.
 *   2L, 2L + 1   loop L's smallest and largest time-base sum of REPS runs
 *   42 + L       the time-base ticks loop L's REPS runs took, whole
 *   63           the sibling's create rc (all ones: none created)
 *   64           its join rc (all ones: not joined)
 *   65           its exit value (expected 0x5157)
 *   66           1 when it reported it runs
 *   67           the handoffs whose wait for FLAG ran out (expected 0)
 *   68           REPS
 *   69           1 when every stored word is V after the runs
 *   70           0x5053434c ("PSCL"): the probe wrote every word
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

#define MODES   3
#define SETS    7
#define LOOPS   (MODES * SETS)
#define WORDS   71
#define PAYLOAD (WORDS * 8)
#define REPS    8
#define ITER    64
#define V       0x53544F52u
#define BUF_BYTES 0x21000u
#define A_OFF     0x0u
#define A2_OFF    0x10000u
#define B_OFF     0x80u
#define C_OFF     0x100u
#define S_OFF     0x20000u
#define T_OFF     0x20800u
#define GO_OFF    0x1000u
#define FLAG_OFF  0x1080u
#define SIB_OFF   0x1100u
#define STOP_OFF  0x1180u

/* The main thread waits at most 1 s for the sibling to start. */
#define START_WAIT_TB 79800000ull
/* The spins of one handoff the main thread waits for FLAG at most. */
#define HANDOFF_SPINS 100000000u

static volatile unsigned char out[PAYLOAD] __attribute__((aligned(128)));
static volatile unsigned char buf[BUF_BYTES] __attribute__((aligned(128)));

static volatile unsigned int started;

#define EA(p) ((u64)(unsigned long)(const void *)(p))
#define WORD(off) (*(volatile unsigned int *)(EA(&buf[0]) + (off)))
#define DWORD(off) (*(volatile u64 *)(EA(&buf[0]) + (off)))

static struct cg_thread_param sibling_param __attribute__((aligned(8)));

CGOV_DEFINE_PUT(out)

static void sibling_entry(void *arg)
{
    unsigned int last = 0;
    (void)arg;
    started = 1;
    for (;;) {
        unsigned int go;
        u64 line;
        while ((go = WORD(GO_OFF)) == last && !WORD(STOP_OFF)) {
        }
        if (WORD(STOP_OFF))
            break;
        last = go;
        line = DWORD(SIB_OFF);
        if (line) {
            register u64 rl __asm__("9") = line;
            register u64 rv __asm__("6") = V;
            __asm__ volatile ("stw 6,0(9)" : : "r"(rl), "r"(rv) : "memory");
        }
        WORD(FLAG_OFF) = go;
    }
    syscall1_noreturn(SYS_PPU_THREAD_EXIT, 0x5157);
    for (;;) { }
}

/* Step 4 of one iteration: the time base, STORE, a sync and the time
 * base again. The lines are A in r8, A' in r7, B in r6 and C in r5; V
 * is in r4. */
#define TIMED(name, store)                                              \
static u64 __attribute__((noinline))                                    \
name(u64 x)                                                             \
{                                                                       \
    register u64 a __asm__("8") = x + A_OFF;                            \
    register u64 a2 __asm__("7") = x + A2_OFF;                          \
    register u64 b __asm__("6") = x + B_OFF;                            \
    register u64 c __asm__("5") = x + C_OFF;                            \
    register u64 v __asm__("4") = V;                                    \
    u64 t0, t1;                                                         \
    __asm__ volatile ("mftb %[t0]\n\t"                                  \
                      store                                             \
                      "sync\n\t"                                        \
                      "mftb %[t1]"                                      \
                      : [t0] "=&r"(t0), [t1] "=r"(t1)                   \
                      : "r"(a), "r"(a2), "r"(b), "r"(c), "r"(v)         \
                      : "memory");                                      \
    return t1 - t0;                                                     \
}

TIMED(store_a, "stw 4,0(8)\n\t")
TIMED(store_ac, "stw 4,0(8)\n\tstw 4,0(5)\n\t")
TIMED(store_c, "stw 4,0(5)\n\t")
TIMED(store_a2a, "stw 4,0(7)\n\tstw 4,0(8)\n\t")
TIMED(store_a2ac, "stw 4,0(7)\n\tstw 4,0(8)\n\tstw 4,0(5)\n\t")
TIMED(store_ab, "stw 4,0(8)\n\tstw 4,0(6)\n\t")
TIMED(store_a2ab, "stw 4,0(7)\n\tstw 4,0(8)\n\tstw 4,0(6)\n\t")

static u64 timed_stores(unsigned m, u64 x)
{
    switch (m) {
    case 0: return store_a(x);
    case 1: return store_ac(x);
    case 2: return store_c(x);
    case 3: return store_a2a(x);
    case 4: return store_a2ac(x);
    case 5: return store_ab(x);
    default: return store_a2ab(x);
    }
}

/* Step 1: flush every line a store writes. */
static void flush_lines(u64 x)
{
    register u64 rx __asm__("9") = x;
    __asm__ volatile ("dcbf 0,9\n\t"
                      "addis 10,9,1\n\t"
                      "dcbf 0,10\n\t"
                      "addi 10,9,0x80\n\t"
                      "dcbf 0,10\n\t"
                      "addi 10,9,0x100\n\t"
                      "dcbf 0,10\n\t"
                      "addis 10,9,2\n\t"
                      "dcbf 0,10\n\t"
                      "addi 10,10,0x800\n\t"
                      "dcbf 0,10\n\t"
                      "sync"
                      : : "r"(rx) : "r10", "memory");
}

/* The last handoff's number, and the handoffs whose wait ran out. */
static unsigned int handoff;
static u64 timeouts;

/* One run of loop `s`, `m`: ITER handoffs. Returns the sum of the timed
 * deltas. */
static u64 run(unsigned s, unsigned m, u64 x)
{
    u64 line = s == 0 ? 0 : x + (s == 1 ? S_OFF : T_OFF);
    u64 sum = 0;
    unsigned i, h = handoff;
    for (i = 0; i < ITER; i++) {
        unsigned n = 0;
        flush_lines(x);
        DWORD(SIB_OFF) = line;
        h++;
        WORD(GO_OFF) = h;
        while (WORD(FLAG_OFF) != h && n < HANDOFF_SPINS)
            n++;
        if (n == HANDOFF_SPINS) {
            timeouts++;
            continue;
        }
        sum += timed_stores(m, x);
    }
    handoff = h;
    return sum;
}

/* The offsets from X of every line a store writes. */
static const u64 offsets[] = { A_OFF, A2_OFF, B_OFF, C_OFF, S_OFF, T_OFF };
#define OFFSETS (sizeof(offsets) / sizeof(offsets[0]))

int main(void)
{
    unsigned i, s, m, held = 1;
    u64 x = EA(&buf[0]);
    unsigned long long tid = 0, retval = 0;
    s32 rc;

    for (i = 0; i < PAYLOAD; i++)
        out[i] = 0;
    /* Every word a store writes holds V already. */
    for (i = 0; i < OFFSETS; i++)
        *(volatile unsigned int *)(x + offsets[i]) = V;
    WORD(GO_OFF) = 0;
    WORD(FLAG_OFF) = 0;
    WORD(STOP_OFF) = 0;
    DWORD(SIB_OFF) = 0;
    __sync_synchronize();

    put(63, ~0ull);
    put(64, ~0ull);
    started = 0;
    rc = cgov_ppu_thread_create(
        &tid, make_thread_param(&sibling_param, (const void *)&sibling_entry),
        0, 0, LOWER_PRIORITY, 0x4000, THREAD_JOINABLE, 0);
    put(63, (u64)(s64)rc);
    if (rc == 0) {
        u64 t0 = timebase();
        while (!started && timebase() - t0 < START_WAIT_TB) {
        }
        put(66, started);
        for (s = 0; s < MODES; s++) {
            for (m = 0; m < SETS; m++) {
                unsigned loop = SETS * s + m, r;
                u64 lo = ~0ull, hi = 0;
                u64 begin = timebase();
                run(s, m, x);
                for (r = 0; r < REPS; r++) {
                    u64 t = run(s, m, x);
                    if (t < lo)
                        lo = t;
                    if (t > hi)
                        hi = t;
                }
                put(42 + loop, timebase() - begin);
                put(2 * loop, lo);
                put(2 * loop + 1, hi);
            }
        }
        WORD(STOP_OFF) = 1;
        __sync_synchronize();
        put(64, (u64)(s64)syscall2_s32(SYS_PPU_THREAD_JOIN, tid, (unsigned long)&retval));
        put(65, retval);
    }
    for (i = 0; i < OFFSETS; i++)
        held &= *(volatile unsigned int *)(x + offsets[i]) == V;
    put(67, timeouts);
    put(68, REPS);
    put(69, held);
    put(70, 0x5053434cull);

    cgov_write_frame(out, PAYLOAD);
    return 0;
}
