/* PPU probe: what an ldbrx costs when its bytes cross from one 32-byte
 * L1 sector into the next inside one 128-byte line, beside an ldx at the
 * same offsets. One thread; no LV2 call before the result frame.
 *
 * Each loop gets its own 8 KB slot of `pool`: a ring of 64 nodes of one
 * line each. Each node holds the next node's address at the loop's
 * offset, in the node's third sector (bytes 64 to 95) or reaching into
 * its fourth:
 *   - an ldbrx loop stores it as a little-endian doubleword, and runs
 *     `ldbrx p,p,o`;
 *   - an ldx loop stores it as a big-endian doubleword, and runs
 *     `ldx p,p,o`.
 * Each loop then runs bdnz, so each load waits for the one before it.
 * Each loop chases its ring 1 << 14 times a run; earlier runs leave the
 * ring in the L1.
 *
 *   loop  load   offset  sector offset  bytes
 *   0     ldbrx  80      16             one sector
 *   1     ldbrx  88      24             one sector, ends at its end
 *   2     ldbrx  92      28             two sectors, each word in one
 *   3     ldbrx  89      25             two sectors, a word across both
 *   4     ldbrx  90      26             two sectors, a word across both
 *   5     ldbrx  93      29             two sectors, a word across both
 *   6     ldbrx  95      31             two sectors, a word across both
 *   7     ldx    80      16             one sector
 *   8     ldx    92      28             two sectors, each word in one
 *   9     ldx    89      25             two sectors, a word across both
 *
 * Payload: big-endian u64 words. For loop L:
 *   2L, 2L + 1   the smallest and the largest time-base delta of REPS runs
 *   32 + L       the effective address of the loop's slot
 *   48 + L       the loop's iterations a run
 * Word 64: the sum of every chase's final pointer (keeps each loop live).
 * Word 65: REPS. Word 66: 0x50505362 ("PPSb"): the probe wrote every word.
 */

#include <sys/process.h>
#include <sys/tty.h>

#include "cgov_lv2.h"
#include "cgov_ppu.h"
#include "cgov_out.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define LOOPS   10
#define WORDS   67
#define PAYLOAD (WORDS * 8)
#define REPS    8

#define NODE    128
#define NODES   64
#define SLOT    (NODES * NODE)
#define ITER    (1u << 14)

static volatile unsigned char out[PAYLOAD] __attribute__((aligned(128)));
static volatile u64 sink;
static unsigned char pool[LOOPS][SLOT] __attribute__((aligned(128)));

#define EA(p) ((u64)(unsigned long)(const void *)(p))

CGOV_DEFINE_PUT(out)

/* Link the ring of `slot`: each node holds, in 8 bytes at `at`, the next
 * node's address, little-endian when `reversed` and big-endian otherwise. */
static void link_ring(unsigned char *slot, unsigned at, int reversed)
{
    unsigned i, b;
    for (i = 0; i < NODES; i++) {
        unsigned next = ((i + 1) % NODES) * NODE;
        u64 link = EA(slot + next);
        unsigned char *to = slot + i * NODE + at;
        for (b = 0; b < 8; b++) {
            unsigned shift = reversed ? 8 * b : 8 * (7 - b);
            to[b] = (unsigned char)(link >> shift);
        }
    }
}

#define LOOP_BEGIN "mtctr %[n]\n" ".p2align 5\n" "1:\n"
#define LOOP_END   "bdnz 1b\n"

static u64 __attribute__((noinline)) chase_ldbrx(u64 p, u64 o, u64 n)
{
    u64 t0 = timebase();
    __asm__ volatile (
        LOOP_BEGIN "ldbrx %[p],%[p],%[o]\n" LOOP_END
        : [p] "+b"(p) : [o] "r"(o), [n] "r"(n) : "ctr", "memory");
    t0 = timebase() - t0;
    sink += p;
    return t0;
}

static u64 __attribute__((noinline)) chase_ldx(u64 p, u64 o, u64 n)
{
    u64 t0 = timebase();
    __asm__ volatile (
        LOOP_BEGIN "ldx %[p],%[p],%[o]\n" LOOP_END
        : [p] "+b"(p) : [o] "r"(o), [n] "r"(n) : "ctr", "memory");
    t0 = timebase() - t0;
    sink += p;
    return t0;
}

struct loop {
    u64 (*run)(u64, u64, u64);
    unsigned off;
    int reversed;
};

static const struct loop LOOP[LOOPS] = {
    { chase_ldbrx, 80, 1 },
    { chase_ldbrx, 88, 1 },
    { chase_ldbrx, 92, 1 },
    { chase_ldbrx, 89, 1 },
    { chase_ldbrx, 90, 1 },
    { chase_ldbrx, 93, 1 },
    { chase_ldbrx, 95, 1 },
    { chase_ldx, 80, 0 },
    { chase_ldx, 92, 0 },
    { chase_ldx, 89, 0 },
};

int main(void)
{
    unsigned i, l, r;

    for (i = 0; i < PAYLOAD; i++)
        out[i] = 0;

    for (l = 0; l < LOOPS; l++) {
        const struct loop *lp = &LOOP[l];
        unsigned char *slot = pool[l];
        u64 lo = ~0ull, hi = 0;
        link_ring(slot, lp->off, lp->reversed);
        for (r = 0; r < REPS; r++) {
            u64 t = lp->run(EA(slot), lp->off, ITER);
            if (t < lo)
                lo = t;
            if (t > hi)
                hi = t;
        }
        put(2 * l, lo);
        put(2 * l + 1, hi);
        put(32 + l, EA(slot));
        put(48 + l, ITER);
    }
    put(64, sink);
    put(65, REPS);
    put(66, 0x50505362ull);

    cgov_write_frame(out, PAYLOAD);
    return 0;
}
