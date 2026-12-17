/* PPU probe: what a dcbf of lines a store just filled costs the flush
 * and the store misses after it. One thread; each iteration of a loop:
 *   1. D dependent addi;
 *   2. the time base, dcbf of the set's lines and a sync;
 *   3. the time base, the set's stores and a sync, the time base.
 * Step 1 follows the last iteration's stores, so D sets the distance
 * from the lines' fill to their dcbf. Each stw writes the word already
 * there, the value V, so every line is dirty at its dcbf. The flush
 * window is step 2 and the store window is step 3.
 *
 * X is the first line of the probe's buffer. The L2 has 512 sets of
 * 128-byte lines, so lines 64 KB apart share one L2 congruence class:
 *   A  = X     A' = X + 0x10000   (class a)
 *   B  = X + 0x80                  (class a + 1)
 *   C  = X + 0x100                 (class a + 2)
 *   E  = X + 0x180                 (class a + 3)
 *
 *   gap d   D
 *   0       256
 *   1       512
 *   2       1024
 *   3       2048
 *
 *   store set m   the stores of step 3, in this order
 *   0             A
 *   1             A, B
 *   2             A, A'
 *   3             A, A', B
 *   4             A, B, C, E
 *
 * Loop L = 5 * d + m.
 *
 * Payload: big-endian u64 words.
 *   4L         loop L's smallest store-window sum of REPS runs
 *   4L + 1     loop L's largest store-window sum
 *   4L + 2     loop L's smallest flush-window sum
 *   4L + 3     loop L's smallest sum of both windows
 *   80         REPS
 *   81         1 when every stored word is V after the runs
 *   82         0x50534648 ("PSFH"): the probe wrote every word
 * The probe makes no system call before its output.
 */

#include <sys/process.h>
#include <sys/tty.h>

#include "cgov_lv2.h"
#include "cgov_ppu.h"
#include "cgov_out.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define GAPS    4
#define SETS    5
#define WORDS   83
#define PAYLOAD (WORDS * 8)
#define REPS    8
#define ITER    64
#define V       0x53544F52u
#define BUF_BYTES 0x10200u
#define A_OFF   0x0u
#define A2_OFF  0x10000u
#define B_OFF   0x80u
#define C_OFF   0x100u
#define E_OFF   0x180u

static volatile unsigned char out[PAYLOAD] __attribute__((aligned(128)));
static volatile unsigned char buf[BUF_BYTES] __attribute__((aligned(128)));
static volatile u64 sink;

#define EA(p) ((u64)(unsigned long)(const void *)(p))

CGOV_DEFINE_PUT(out)

/* One iteration of store set NAME after `rounds` rounds of eight
 * dependent addi: FLUSH, a sync, STORE and a sync. The lines are A in
 * r8, A' in r7, B in r6, C in r5 and E in r3; V is in r4. Returns the
 * store window and stores the flush window to *flush_window. */
#define STEP(name, flush, store)                                        \
static u64 __attribute__((noinline))                                    \
name(u64 x, u64 rounds, u64 *flush_window)                              \
{                                                                       \
    register u64 a __asm__("8") = x + A_OFF;                            \
    register u64 a2 __asm__("7") = x + A2_OFF;                          \
    register u64 b __asm__("6") = x + B_OFF;                            \
    register u64 c __asm__("5") = x + C_OFF;                            \
    register u64 e __asm__("3") = x + E_OFF;                            \
    register u64 v __asm__("4") = V;                                    \
    u64 t = 0, t0, t1, t2;                                              \
    __asm__ volatile ("mtctr %[w]\n"                                    \
                      "1:\n\t"                                          \
                      ".rept 8\n\t"                                     \
                      "addi %[t],%[t],1\n\t"                            \
                      ".endr\n\t"                                       \
                      "bdnz 1b\n\t"                                     \
                      "mftb %[t0]\n\t"                                  \
                      flush                                             \
                      "sync\n\t"                                        \
                      "mftb %[t1]\n\t"                                  \
                      store                                             \
                      "sync\n\t"                                        \
                      "mftb %[t2]"                                      \
                      : [t0] "=&r"(t0), [t1] "=&r"(t1), [t2] "=&r"(t2), \
                        [t] "+&r"(t)                                    \
                      : "r"(a), "r"(a2), "r"(b), "r"(c), "r"(e),        \
                        "r"(v), [w] "r"(rounds)                         \
                      : "ctr", "memory");                               \
    sink += t;                                                          \
    *flush_window = t1 - t0;                                            \
    return t2 - t1;                                                     \
}

STEP(step_a, "dcbf 0,8\n\t", "stw 4,0(8)\n\t")
STEP(step_ab, "dcbf 0,8\n\tdcbf 0,6\n\t", "stw 4,0(8)\n\tstw 4,0(6)\n\t")
STEP(step_aa2, "dcbf 0,8\n\tdcbf 0,7\n\t", "stw 4,0(8)\n\tstw 4,0(7)\n\t")
STEP(step_aa2b, "dcbf 0,8\n\tdcbf 0,7\n\tdcbf 0,6\n\t",
     "stw 4,0(8)\n\tstw 4,0(7)\n\tstw 4,0(6)\n\t")
STEP(step_abce, "dcbf 0,8\n\tdcbf 0,6\n\tdcbf 0,5\n\tdcbf 0,3\n\t",
     "stw 4,0(8)\n\tstw 4,0(6)\n\tstw 4,0(5)\n\tstw 4,0(3)\n\t")

static u64 step(unsigned m, u64 x, u64 rounds, u64 *flush_window)
{
    switch (m) {
    case 0: return step_a(x, rounds, flush_window);
    case 1: return step_ab(x, rounds, flush_window);
    case 2: return step_aa2(x, rounds, flush_window);
    case 3: return step_aa2b(x, rounds, flush_window);
    default: return step_abce(x, rounds, flush_window);
    }
}

/* One run of loop (d, m): ITER iterations. Returns the store-window sum
 * and stores the flush-window sum to *flush_sum. */
static u64 run(unsigned d, unsigned m, u64 x, u64 *flush_sum)
{
    u64 stores = 0, flushes = 0, rounds = 32ull << d;
    unsigned i;
    for (i = 0; i < ITER; i++) {
        u64 f;
        stores += step(m, x, rounds, &f);
        flushes += f;
    }
    *flush_sum = flushes;
    return stores;
}

static const u64 offsets[] = { A_OFF, A2_OFF, B_OFF, C_OFF, E_OFF };
#define OFFSETS (sizeof(offsets) / sizeof(offsets[0]))

int main(void)
{
    unsigned i, d, m, r, held = 1;
    u64 x = EA(&buf[0]);

    for (i = 0; i < PAYLOAD; i++)
        out[i] = 0;
    for (i = 0; i < OFFSETS; i++)
        *(volatile unsigned int *)(x + offsets[i]) = V;
    __sync_synchronize();

    for (d = 0; d < GAPS; d++) {
        for (m = 0; m < SETS; m++) {
            unsigned loop = SETS * d + m;
            u64 lo = ~0ull, hi = 0, flo = ~0ull, both = ~0ull, f;
            run(d, m, x, &f);
            for (r = 0; r < REPS; r++) {
                u64 s = run(d, m, x, &f);
                if (s < lo)
                    lo = s;
                if (s > hi)
                    hi = s;
                if (f < flo)
                    flo = f;
                if (s + f < both)
                    both = s + f;
            }
            put(4 * loop, lo);
            put(4 * loop + 1, hi);
            put(4 * loop + 2, flo);
            put(4 * loop + 3, both);
        }
    }
    for (i = 0; i < OFFSETS; i++)
        held &= *(volatile unsigned int *)(x + offsets[i]) == V;
    put(80, REPS);
    put(81, held);
    put(82, 0x50534648ull);

    cgov_write_frame(out, PAYLOAD);
    return 0;
}
