/* PPU probe: what an ldx and an ldux cost when their bytes cross from one
 * 32-byte L1 sector into the next inside one 128-byte line, each at the
 * same offsets and in the same ring. One thread; no LV2 call before the
 * result frame.
 *
 * Each loop gets its own 16 KB slot of `pool`: a ring of 64 nodes of one
 * line (128 bytes). Each node holds, at the loop's offset, the next node's
 * address as a big-endian doubleword. The offset is in the node's third
 * sector (bytes 64 to 95) or reaches into its fourth. The chase pointer p
 * is a node's address. The bodies, each with o = offset:
 *   - ldx mr:  `ldx q,p,o; mr p,q`
 *   - ldux mr: `ldux q,p,o; mr p,q`, which also writes p + o to p before
 *              the mr replaces it
 * Each loop then runs bdnz, so each load waits for the one before it.
 * Each loop chases its ring 1 << 14 times a run; earlier runs leave the
 * ring in the L1.
 *
 *   loop  body     offset  sector offset  bytes
 *   0     ldx mr   80      16             one sector
 *   1     ldux mr  80      16             one sector
 *   2     ldx mr   92      28             two sectors, each word in one
 *   3     ldux mr  92      28             two sectors, each word in one
 *   4     ldx mr   89      25             two sectors, a word across both
 *   5     ldux mr  89      25             two sectors, a word across both
 *   6     ldx mr   93      29             two sectors, a word across both
 *   7     ldux mr  93      29             two sectors, a word across both
 *
 * Payload: big-endian u64 words. For loop L:
 *   2L, 2L + 1   the smallest and the largest time-base delta of REPS runs
 *   16 + L       the effective address of the loop's slot
 *   32 + L       the loop's iterations a run
 * Word 48: the sum of every chase's final pointer (keeps each loop live).
 * Word 49: REPS. Word 50: 0x50505358 ("PPSX"): the probe wrote every word.
 */

#include <sys/process.h>
#include <sys/tty.h>

#include "cgov_lv2.h"
#include "cgov_ppu.h"
#include "cgov_out.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define LOOPS   8
#define WORDS   51
#define PAYLOAD (WORDS * 8)
#define REPS    8

#define NODES   64
#define NODE    128
#define SLOT    (NODES * NODE)
#define ITER    (1u << 14)

static volatile unsigned char out[PAYLOAD] __attribute__((aligned(128)));
static volatile u64 sink;
static unsigned char pool[LOOPS][SLOT] __attribute__((aligned(128)));

#define EA(p) ((u64)(unsigned long)(const void *)(p))

CGOV_DEFINE_PUT(out)

/* Link the ring of `slot`: each node holds, in 8 bytes at `at`, the next
 * node's address, big-endian. */
static void link_ring(unsigned char *slot, unsigned at)
{
    unsigned i, b;
    for (i = 0; i < NODES; i++) {
        unsigned next = ((i + 1) % NODES) * NODE;
        u64 link = EA(slot + next);
        unsigned char *to = slot + i * NODE + at;
        for (b = 0; b < 8; b++)
            to[b] = (unsigned char)(link >> (8 * (7 - b)));
    }
}

#define LOOP_BEGIN "mtctr %[n]\n" ".p2align 5\n" "1:\n"
#define LOOP_END   "bdnz 1b\n"

/* A chase of `OP q,p,o; mr p,q` with o = OFF, OP ldx or ldux. */
#define CHASE_X(OP, OFF)                                                   \
    static u64 __attribute__((noinline)) chase_##OP##_##OFF(u64 p, u64 n) \
    {                                                                      \
        u64 q = 0;                                                         \
        u64 o = OFF;                                                       \
        u64 t0 = timebase();                                               \
        __asm__ volatile (                                                 \
            LOOP_BEGIN #OP " %[q],%[p],%[o]\n" "mr %[p],%[q]\n"            \
            LOOP_END                                                       \
            : [p] "+b"(p), [q] "=&r"(q)                                    \
            : [o] "r"(o), [n] "r"(n) : "ctr", "memory");                   \
        t0 = timebase() - t0;                                              \
        sink += p + q;                                                     \
        return t0;                                                         \
    }

CHASE_X(ldx, 80)
CHASE_X(ldx, 89)
CHASE_X(ldx, 92)
CHASE_X(ldx, 93)
CHASE_X(ldux, 80)
CHASE_X(ldux, 89)
CHASE_X(ldux, 92)
CHASE_X(ldux, 93)

struct loop {
    u64 (*run)(u64, u64);
    unsigned off;
};

static const struct loop LOOP[LOOPS] = {
    { chase_ldx_80, 80 },
    { chase_ldux_80, 80 },
    { chase_ldx_92, 92 },
    { chase_ldux_92, 92 },
    { chase_ldx_89, 89 },
    { chase_ldux_89, 89 },
    { chase_ldx_93, 93 },
    { chase_ldux_93, 93 },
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
        link_ring(slot, lp->off);
        for (r = 0; r < REPS; r++) {
            u64 t = lp->run(EA(slot), ITER);
            if (t < lo)
                lo = t;
            if (t > hi)
                hi = t;
        }
        put(2 * l, lo);
        put(2 * l + 1, hi);
        put(16 + l, EA(slot));
        put(32 + l, ITER);
    }
    put(48, sink);
    put(49, REPS);
    put(50, 0x50505358ull);

    cgov_write_frame(out, PAYLOAD);
    return 0;
}
