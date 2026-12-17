/* PPU probe: what an stdu costs when its bytes cross from one 32-byte L1
 * sector into the next inside one 128-byte line, beside an std at the
 * same offsets. One thread; no LV2 call before the result frame.
 *
 * Each loop gets its own 128-byte line of `pool`, warm in the L1 after
 * the first store, and runs its store and bdnz 1 << 14 times a run. The
 * base p is the line plus a skew of 0 to 3 bytes, because the DS field
 * of std and stdu holds only multiples of 4. A stdu loop runs
 * `stdu v,<disp>(p); addi p,p,-<disp>`, so p comes back to the line plus
 * the skew. An std loop runs `std v,<disp>(p)`. The store's data is a
 * fixed register, so no iteration waits on another's result.
 *
 *   loop  store  disp  skew  sector offset  bytes
 *   0     stdu   16    0     16             one sector
 *   1     stdu   28    0     28             two sectors, each word in one
 *   2     stdu   28    1     29             two sectors, a word across both
 *   3     stdu   24    1     25             two sectors, a word across both
 *   4     stdu   28    2     30             two sectors, a word across both
 *   5     stdu   28    3     31             two sectors, a word across both
 *   6     stdu   16    1     17             one sector
 *   7     std    28    0     28             two sectors, each word in one
 *   8     std    28    1     29             two sectors, a word across both
 *   9     std    24    1     25             two sectors, a word across both
 *
 * Payload: big-endian u64 words. For loop L:
 *   2L, 2L + 1   the smallest and the largest time-base delta of REPS runs
 *   40 + L       the effective address of the loop's line
 *   64 + L       the loop's iterations a run
 * Word 88: the sum of the loops' lines' first doublewords (keeps each
 * loop live).
 * Word 89: REPS. Word 90: 0x50505375 ("PPSu"): the probe wrote every word.
 */

#include <sys/process.h>
#include <sys/tty.h>

#include "cgov_lv2.h"
#include "cgov_ppu.h"
#include "cgov_out.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define LOOPS   10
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

#define STDU_LOOP(NAME, DISP)                                              \
static u64 __attribute__((noinline)) NAME(u64 p, u64 n)                   \
{                                                                          \
    u64 v = 0x0102030405060708ull;                                         \
    u64 t0 = timebase();                                                   \
    __asm__ volatile (                                                     \
        LOOP_BEGIN "stdu %[v]," #DISP "(%[p])\n"                           \
        "addi %[p],%[p],-" #DISP "\n" LOOP_END                             \
        : [p] "+b"(p) : [v] "r"(v), [n] "r"(n) : "ctr", "memory");         \
    t0 = timebase() - t0;                                                  \
    return t0;                                                             \
}

#define STD_LOOP(NAME, DISP)                                               \
static u64 __attribute__((noinline)) NAME(u64 p, u64 n)                   \
{                                                                          \
    u64 v = 0x0102030405060708ull;                                         \
    u64 t0 = timebase();                                                   \
    __asm__ volatile (                                                     \
        LOOP_BEGIN "std %[v]," #DISP "(%[p])\n" LOOP_END                   \
        : : [p] "b"(p), [v] "r"(v), [n] "r"(n) : "ctr", "memory");         \
    t0 = timebase() - t0;                                                  \
    return t0;                                                             \
}

STDU_LOOP(store_stdu_16, 16)
STDU_LOOP(store_stdu_24, 24)
STDU_LOOP(store_stdu_28, 28)
STD_LOOP(store_std_24, 24)
STD_LOOP(store_std_28, 28)

struct loop {
    u64 (*run)(u64, u64);
    unsigned skew;
};

static const struct loop LOOP[LOOPS] = {
    { store_stdu_16, 0 },
    { store_stdu_28, 0 },
    { store_stdu_28, 1 },
    { store_stdu_24, 1 },
    { store_stdu_28, 2 },
    { store_stdu_28, 3 },
    { store_stdu_16, 1 },
    { store_std_28, 0 },
    { store_std_28, 1 },
    { store_std_24, 1 },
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
            u64 t = lp->run(EA(line) + lp->skew, ITER);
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
    put(90, 0x50505375ull);

    cgov_write_frame(out, PAYLOAD);
    return 0;
}
