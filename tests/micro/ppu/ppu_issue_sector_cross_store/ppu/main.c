/* PPU probe: what an integer doubleword store costs when its bytes cross
 * from one 32-byte L1 sector into the next inside one 128-byte line, by
 * where in the sector it starts. One thread; no LV2 call before the
 * result frame.
 *
 * Each loop gets its own 128-byte line of `pool`, warm in the L1 after
 * the first store, and runs `std r4,<off>(r3); bdnz` 1 << 14 times a
 * run. The store's data is a fixed register, so no iteration waits on
 * another's result: the loop's time is the cost of its store and of the
 * instruction after it.
 *
 *   loop  offset  sector offset  bytes
 *   0     16      16             one sector
 *   1     24      24             one sector, ends at its end
 *   2     28      28             two sectors, each word in one
 *
 * Payload: big-endian u64 words. For loop L:
 *   2L, 2L + 1   the smallest and the largest time-base delta of REPS runs
 *   8 + L        the effective address of the loop's line
 *   16 + L       the loop's iterations a run
 * Word 24: the sum of the loops' lines' first doublewords (keeps each
 * loop live).
 * Word 25: REPS. Word 26: 0x50505373 ("PPSs"): the probe wrote every word.
 */

#include <sys/process.h>
#include <sys/tty.h>

#include "cgov_lv2.h"
#include "cgov_ppu.h"
#include "cgov_out.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define LOOPS   3
#define WORDS   27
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

#define STORE_LOOP(NAME, OFF)                                              \
static u64 __attribute__((noinline)) NAME(u64 p, u64 n)                    \
{                                                                          \
    u64 v = 0x0102030405060708ull;                                         \
    u64 t0 = timebase();                                                   \
    __asm__ volatile (                                                     \
        LOOP_BEGIN "std %[v]," #OFF "(%[p])\n" LOOP_END                    \
        : : [p] "b"(p), [v] "r"(v), [n] "r"(n) : "ctr", "memory");         \
    t0 = timebase() - t0;                                                  \
    return t0;                                                             \
}

STORE_LOOP(store_16, 16)
STORE_LOOP(store_24, 24)
STORE_LOOP(store_28, 28)

static u64 (*const RUN[LOOPS])(u64, u64) = { store_16, store_24, store_28 };

int main(void)
{
    unsigned i, l, r;
    u64 sum = 0;

    for (i = 0; i < PAYLOAD; i++)
        out[i] = 0;

    for (l = 0; l < LOOPS; l++) {
        unsigned char *line = pool[l];
        u64 lo = ~0ull, hi = 0;
        for (r = 0; r < REPS; r++) {
            u64 t = RUN[l](EA(line), ITER);
            if (t < lo)
                lo = t;
            if (t > hi)
                hi = t;
        }
        put(2 * l, lo);
        put(2 * l + 1, hi);
        put(8 + l, EA(line));
        put(16 + l, ITER);
        for (i = 0; i < 8; i++)
            sum += line[i];
    }
    sink = sum;
    put(24, sum);
    put(25, REPS);
    put(26, 0x50505373ull);

    cgov_write_frame(out, PAYLOAD);
    return 0;
}
