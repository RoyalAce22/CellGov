/* PPU probe: what a store costs when its bytes cross from one 32-byte L1
 * sector into the next inside one 128-byte line, by form, by width and
 * by where in the sector it starts. One thread; no LV2 call before the
 * result frame.
 *
 * Each loop gets its own 128-byte line of `pool`, warm in the L1 after
 * the first store, and runs its store and bdnz 1 << 14 times a run. An
 * X-form loop runs `<store> v,p,o`. A stdu loop runs
 * `stdu v,<off>(p); addi p,p,-<off>`, so p comes back to the line. The
 * store's data is a fixed register, so no iteration waits on another's
 * result.
 *
 *   loop  store   sector offset  bytes
 *   0     stwx    16             one sector
 *   1     stwx    28             one sector, ends at its end
 *   2     stwx    30             two sectors, each halfword in one
 *   3     stwx    29             two sectors, a halfword across both
 *   4     stwx    31             two sectors, a halfword across both
 *   5     sthx    16             one sector
 *   6     sthx    30             one sector, ends at its end
 *   7     sthx    31             two sectors
 *   8     stfdx   16             one sector
 *   9     stfdx   28             two sectors, each word in one
 *   10    stdx    28             two sectors, each word in one
 *   11    stdx    25             two sectors, a word across both
 *   12    stdx    26             two sectors, a word across both
 *   13    stdx    29             two sectors, a word across both
 *   14    stdx    31             two sectors, a word across both
 *   15    stdbrx  16             one sector
 *   16    stdbrx  28             two sectors, each word in one
 *   17    stdu    16             one sector
 *   18    stdu    28             two sectors, each word in one
 *
 * Payload: big-endian u64 words. For loop L:
 *   2L, 2L + 1   the smallest and the largest time-base delta of REPS runs
 *   40 + L       the effective address of the loop's line
 *   64 + L       the loop's iterations a run
 * Word 88: the sum of the loops' lines' first doublewords (keeps each
 * loop live).
 * Word 89: REPS. Word 90: 0x50505377 ("PPSw"): the probe wrote every word.
 */

#include <sys/process.h>
#include <sys/tty.h>

#include "cgov_lv2.h"
#include "cgov_ppu.h"
#include "cgov_out.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define LOOPS   19
#define WORDS   91
#define PAYLOAD (WORDS * 8)
#define REPS    8

#define LINE    128
#define ITER    (1u << 14)

static volatile unsigned char out[PAYLOAD] __attribute__((aligned(128)));
static volatile u64 sink;
static unsigned char pool[LOOPS][LINE] __attribute__((aligned(128)));

#define EA(p) ((u64)(unsigned long)(const void *)(p))

CGOV_DEFINE_PUT(out)

#define LOOP_BEGIN "mtctr %[n]\n" ".p2align 5\n" "1:\n"
#define LOOP_END   "bdnz 1b\n"

#define X_LOOP(NAME, INSN)                                                 \
static u64 __attribute__((noinline)) NAME(u64 p, u64 o, u64 n)            \
{                                                                          \
    u64 v = 0x0102030405060708ull;                                         \
    u64 t0 = timebase();                                                   \
    __asm__ volatile (                                                     \
        LOOP_BEGIN INSN " %[v],%[p],%[o]\n" LOOP_END                       \
        : : [p] "b"(p), [o] "r"(o), [v] "r"(v), [n] "r"(n)                 \
        : "ctr", "memory");                                                \
    t0 = timebase() - t0;                                                  \
    return t0;                                                             \
}

X_LOOP(store_stwx, "stwx")
X_LOOP(store_sthx, "sthx")
X_LOOP(store_stdx, "stdx")
X_LOOP(store_stdbrx, "stdbrx")

static u64 __attribute__((noinline)) store_stfdx(u64 p, u64 o, u64 n)
{
    double v = 1.5;
    u64 t0 = timebase();
    __asm__ volatile (
        LOOP_BEGIN "stfdx %[v],%[p],%[o]\n" LOOP_END
        : : [p] "b"(p), [o] "r"(o), [v] "f"(v), [n] "r"(n)
        : "ctr", "memory");
    t0 = timebase() - t0;
    return t0;
}

#define STDU_LOOP(NAME, OFF)                                               \
static u64 __attribute__((noinline)) NAME(u64 p, u64 o, u64 n)            \
{                                                                          \
    u64 v = 0x0102030405060708ull;                                         \
    u64 t0;                                                                \
    (void)o;                                                               \
    t0 = timebase();                                                       \
    __asm__ volatile (                                                     \
        LOOP_BEGIN "stdu %[v]," #OFF "(%[p])\n"                            \
        "addi %[p],%[p],-" #OFF "\n" LOOP_END                              \
        : [p] "+b"(p) : [v] "r"(v), [n] "r"(n) : "ctr", "memory");         \
    t0 = timebase() - t0;                                                  \
    return t0;                                                             \
}

STDU_LOOP(store_stdu_16, 16)
STDU_LOOP(store_stdu_28, 28)

struct loop {
    u64 (*run)(u64, u64, u64);
    unsigned off;
};

static const struct loop LOOP[LOOPS] = {
    { store_stwx, 16 },
    { store_stwx, 28 },
    { store_stwx, 30 },
    { store_stwx, 29 },
    { store_stwx, 31 },
    { store_sthx, 16 },
    { store_sthx, 30 },
    { store_sthx, 31 },
    { store_stfdx, 16 },
    { store_stfdx, 28 },
    { store_stdx, 28 },
    { store_stdx, 25 },
    { store_stdx, 26 },
    { store_stdx, 29 },
    { store_stdx, 31 },
    { store_stdbrx, 16 },
    { store_stdbrx, 28 },
    { store_stdu_16, 16 },
    { store_stdu_28, 28 },
};

int main(void)
{
    unsigned i, l, r;
    u64 sum = 0;

    for (i = 0; i < PAYLOAD; i++)
        out[i] = 0;

    for (l = 0; l < LOOPS; l++) {
        const struct loop *lp = &LOOP[l];
        unsigned char *line = pool[l];
        u64 lo = ~0ull, hi = 0;
        for (r = 0; r < REPS; r++) {
            u64 t = lp->run(EA(line), lp->off, ITER);
            if (t < lo)
                lo = t;
            if (t > hi)
                hi = t;
        }
        put(2 * l, lo);
        put(2 * l + 1, hi);
        put(40 + l, EA(line));
        put(64 + l, ITER);
        for (i = 0; i < 8; i++)
            sum += line[i];
    }
    sink = sum;
    put(88, sum);
    put(89, REPS);
    put(90, 0x50505377ull);

    cgov_write_frame(out, PAYLOAD);
    return 0;
}
