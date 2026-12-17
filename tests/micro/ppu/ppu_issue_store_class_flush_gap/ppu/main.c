/* PPU probe: why a store miss behind a pair of store misses in one L2
 * congruence class adds a class hold in one shape and not in another.
 * One thread; each iteration of a loop:
 *   1. when the lines are clean (c = 1), dcbst of every line and a sync;
 *   2. WAIT dependent addi, so every earlier write-back is done;
 *   3. the time base, then dcbf of the set's lines and a sync;
 *   4. when g = 1, WAIT dependent addi;
 *   5. the time base, the set's stores, a sync, the time base;
 *   6. CHAIN dependent addi.
 * The flush window is step 3 to step 5's first read, so it holds the
 * wait of step 4 when g = 1. The store window is step 5.
 *
 * X is the first line of the probe's buffer. The L2 has 512 sets of
 * 128-byte lines, so lines 64 KB apart share one L2 congruence class:
 *   A  = X     A' = X + 0x10000   (class a)
 *   B  = X + 0x80                  (class a + 1)
 *   C  = X + 0x100                 (class a + 2)
 *
 *   store set m   the stores of step 5, in this order
 *   0             A
 *   1             A, B
 *   2             A, A'
 *   3             A, A', B
 *   4             A, A', C
 *
 * Loop L = 10 * c + 5 * g + m. Each stw writes the word already there,
 * the value V, so a line is dirty after its store until a dcbst.
 *
 * Payload: big-endian u64 words.
 *   3L         loop L's smallest store-window sum of REPS runs
 *   3L + 1     loop L's largest store-window sum
 *   3L + 2     loop L's smallest flush-window sum
 *   60         REPS
 *   61         1 when every stored word is V after the runs
 *   62         0x50534647 ("PSFG"): the probe wrote every word
 * The probe makes no system call before its output.
 */

#include <sys/process.h>
#include <sys/tty.h>

#include "cgov_lv2.h"
#include "cgov_ppu.h"
#include "cgov_out.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define SETS    5
#define LOOPS   20
#define WORDS   63
#define PAYLOAD (WORDS * 8)
#define REPS    8
#define ITER    64
#define CHAIN   256
/* WAIT is 8 * WAIT_ROUNDS dependent addi. */
#define WAIT_ROUNDS 256u
#define V       0x53544F52u
#define BUF_BYTES 0x10200u
#define A_OFF   0x0u
#define A2_OFF  0x10000u
#define B_OFF   0x80u
#define C_OFF   0x100u

static volatile unsigned char out[PAYLOAD] __attribute__((aligned(128)));
static volatile unsigned char buf[BUF_BYTES] __attribute__((aligned(128)));
static volatile u64 sink;

#define EA(p) ((u64)(unsigned long)(const void *)(p))
#define STR2(x) #x
#define STR(x) STR2(x)

CGOV_DEFINE_PUT(out)

/* WAIT_ROUNDS rounds of eight dependent addi. */
#define WAIT_ASM                                                        \
    "mtctr %[w]\n"                                                      \
    "3:\n\t"                                                            \
    ".rept 8\n\t"                                                       \
    "addi %[t],%[t],1\n\t"                                              \
    ".endr\n\t"                                                         \
    "bdnz 3b\n\t"

/* Steps 1 and 2: with `clean`, dcbst of every line and a sync; then
 * WAIT. */
static void __attribute__((noinline)) settle(u64 x, unsigned clean)
{
    register u64 a __asm__("8") = x + A_OFF;
    register u64 a2 __asm__("7") = x + A2_OFF;
    register u64 b __asm__("6") = x + B_OFF;
    register u64 c __asm__("5") = x + C_OFF;
    u64 t = 0;
    if (clean)
        __asm__ volatile ("dcbst 0,%0\n\tdcbst 0,%1\n\tdcbst 0,%2\n\t"
                          "dcbst 0,%3\n\tsync"
                          : : "r"(a), "r"(a2), "r"(b), "r"(c) : "memory");
    __asm__ volatile (WAIT_ASM
                      : [t] "+r"(t)
                      : [w] "r"((u64)WAIT_ROUNDS)
                      : "ctr");
    sink += t;
}

/* Steps 3 to 6 of store set NAME: FLUSH, a sync, the wait when `gap`,
 * STORE, a sync and the chain. The lines are A in r8, A' in r7, B in r6
 * and C in r5; V is in r4. Returns the store window and stores the
 * flush window to *flush. */
#define STEP(name, flush, store)                                        \
static u64 __attribute__((noinline))                                    \
name(u64 x, u64 gap, u64 *flush_window)                                 \
{                                                                       \
    register u64 a __asm__("8") = x + A_OFF;                            \
    register u64 a2 __asm__("7") = x + A2_OFF;                          \
    register u64 b __asm__("6") = x + B_OFF;                            \
    register u64 c __asm__("5") = x + C_OFF;                            \
    register u64 v __asm__("4") = V;                                    \
    u64 t = 0, t0, t1, t2;                                              \
    __asm__ volatile ("mftb %[t0]\n\t"                                  \
                      flush                                             \
                      "sync\n\t"                                        \
                      "cmpdi %[g],0\n\t"                                \
                      "beq 2f\n\t"                                      \
                      WAIT_ASM                                          \
                      "2:\n\t"                                          \
                      "mftb %[t1]\n\t"                                  \
                      store                                             \
                      "sync\n\t"                                        \
                      "mftb %[t2]\n\t"                                  \
                      ".rept " STR(CHAIN) "\n\t"                        \
                      "addi %[t],%[t],1\n\t"                            \
                      ".endr"                                           \
                      : [t0] "=&r"(t0), [t1] "=&r"(t1), [t2] "=&r"(t2), \
                        [t] "+&r"(t)                                    \
                      : "r"(a), "r"(a2), "r"(b), "r"(c), "r"(v),        \
                        [g] "r"(gap), [w] "r"((u64)WAIT_ROUNDS)         \
                      : "ctr", "cr0", "memory");                        \
    sink += t;                                                          \
    *flush_window = t1 - t0;                                            \
    return t2 - t1;                                                     \
}

STEP(step_a, "dcbf 0,8\n\t", "stw 4,0(8)\n\t")
STEP(step_ab, "dcbf 0,8\n\tdcbf 0,6\n\t", "stw 4,0(8)\n\tstw 4,0(6)\n\t")
STEP(step_aa2, "dcbf 0,8\n\tdcbf 0,7\n\t", "stw 4,0(8)\n\tstw 4,0(7)\n\t")
STEP(step_aa2b, "dcbf 0,8\n\tdcbf 0,7\n\tdcbf 0,6\n\t",
     "stw 4,0(8)\n\tstw 4,0(7)\n\tstw 4,0(6)\n\t")
STEP(step_aa2c, "dcbf 0,8\n\tdcbf 0,7\n\tdcbf 0,5\n\t",
     "stw 4,0(8)\n\tstw 4,0(7)\n\tstw 4,0(5)\n\t")

static u64 step(unsigned m, u64 x, u64 gap, u64 *flush_window)
{
    switch (m) {
    case 0: return step_a(x, gap, flush_window);
    case 1: return step_ab(x, gap, flush_window);
    case 2: return step_aa2(x, gap, flush_window);
    case 3: return step_aa2b(x, gap, flush_window);
    default: return step_aa2c(x, gap, flush_window);
    }
}

/* One run of loop (c, g, m): ITER iterations. Returns the store-window
 * sum and stores the flush-window sum to *flush_sum. */
static u64 run(unsigned c, unsigned g, unsigned m, u64 x, u64 *flush_sum)
{
    u64 stores = 0, flushes = 0;
    unsigned i;
    for (i = 0; i < ITER; i++) {
        u64 f;
        settle(x, c);
        stores += step(m, x, g, &f);
        flushes += f;
    }
    *flush_sum = flushes;
    return stores;
}

static const u64 offsets[] = { A_OFF, A2_OFF, B_OFF, C_OFF };
#define OFFSETS (sizeof(offsets) / sizeof(offsets[0]))

int main(void)
{
    unsigned i, c, g, m, r, held = 1;
    u64 x = EA(&buf[0]);

    for (i = 0; i < PAYLOAD; i++)
        out[i] = 0;
    for (i = 0; i < OFFSETS; i++)
        *(volatile unsigned int *)(x + offsets[i]) = V;
    __sync_synchronize();

    for (c = 0; c < 2; c++) {
        for (g = 0; g < 2; g++) {
            for (m = 0; m < SETS; m++) {
                unsigned loop = 10 * c + 5 * g + m;
                u64 lo = ~0ull, hi = 0, flo = ~0ull, f;
                run(c, g, m, x, &f);
                for (r = 0; r < REPS; r++) {
                    u64 s = run(c, g, m, x, &f);
                    if (s < lo)
                        lo = s;
                    if (s > hi)
                        hi = s;
                    if (f < flo)
                        flo = f;
                }
                put(3 * loop, lo);
                put(3 * loop + 1, hi);
                put(3 * loop + 2, flo);
            }
        }
    }
    for (i = 0; i < OFFSETS; i++)
        held &= *(volatile unsigned int *)(x + offsets[i]) == V;
    put(60, REPS);
    put(61, held);
    put(62, 0x50534647ull);

    cgov_write_frame(out, PAYLOAD);
    return 0;
}
