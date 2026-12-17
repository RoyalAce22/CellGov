/* PPU probe: what an stwux and an stdux cost when their bytes cross from
 * one 32-byte L1 sector into the next inside one 128-byte line, at the
 * sector offsets ppu_issue_sector_cross_store_forms did not time. One
 * thread; no LV2 call before the result frame.
 *
 * Each loop gets its own 128-byte line of `pool`, warm in the L1 after
 * the first store, and runs `<store>ux v,p,o; subf p,o,p` and bdnz
 * 1 << 14 times a run, so p comes back to the line. The store's data is a
 * fixed register, so no iteration waits on another's result.
 *
 *   loop  store   sector offset  bytes
 *   0     stwux   30             two sectors, each halfword in one
 *   1     stwux   31             two sectors, a halfword across both
 *   2     stdux   26             two sectors, a word across both
 *   3     stdux   27             two sectors, a word across both
 *   4     stdux   29             two sectors, a word across both
 *   5     stdux   30             two sectors, a word across both
 *   6     stdux   31             two sectors, a word across both
 *
 * Payload: big-endian u64 words. For loop L:
 *   2L, 2L + 1   the smallest and the largest time-base delta of REPS runs
 *   40 + L       the effective address of the loop's line
 *   64 + L       the loop's iterations a run
 * Word 88: the sum of the loops' lines' first doublewords (keeps each
 * loop live).
 * Word 89: REPS. Word 90: 0x50505367 ("PPSg"): the probe wrote every word.
 */

#include <sys/process.h>
#include <sys/tty.h>

#include "cgov_lv2.h"
#include "cgov_ppu.h"
#include "cgov_out.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define LOOPS   7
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

#define UX_LOOP(NAME, INSN)                                                \
static u64 __attribute__((noinline)) NAME(u64 p, u64 o, u64 n)            \
{                                                                          \
    u64 v = 0x0102030405060708ull;                                         \
    u64 t0 = timebase();                                                   \
    __asm__ volatile (                                                     \
        LOOP_BEGIN INSN " %[v],%[p],%[o]\n"                                \
        "subf %[p],%[o],%[p]\n" LOOP_END                                   \
        : [p] "+b"(p) : [o] "r"(o), [v] "r"(v), [n] "r"(n)                 \
        : "ctr", "memory");                                                \
    t0 = timebase() - t0;                                                  \
    return t0;                                                             \
}

UX_LOOP(store_stwux, "stwux")
UX_LOOP(store_stdux, "stdux")

struct loop {
    u64 (*run)(u64, u64, u64);
    unsigned off;
};

static const struct loop LOOP[LOOPS] = {
    { store_stwux, 30 },
    { store_stwux, 31 },
    { store_stdux, 26 },
    { store_stdux, 27 },
    { store_stdux, 29 },
    { store_stdux, 30 },
    { store_stdux, 31 },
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
    put(90, 0x50505367ull);

    cgov_write_frame(out, PAYLOAD);
    return 0;
}
