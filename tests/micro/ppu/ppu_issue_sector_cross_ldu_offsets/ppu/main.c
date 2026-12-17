/* PPU probe: what an ld and an ldu cost when a word half of the load
 * crosses from one 32-byte L1 sector into the next inside one 128-byte
 * line, at sector offsets 26, 27, 29, 30 and 31. One thread; no LV2 call
 * before the result frame.
 *
 * Each loop gets its own 16 KB slot of `pool`: a ring of 64 nodes of one
 * line (128 bytes). Each node holds, at the loop's offset, the next node's
 * address plus the loop's skew, as a big-endian doubleword. The offset is
 * in the node's third sector (bytes 64 to 95) and the load reaches into
 * its fourth. The chase pointer p is a node's address plus the skew, so a
 * DS-form displacement of offset less skew (a multiple of 4) reaches the
 * offset. The bodies:
 *   - ld mr:  `ld q,d(p); mr p,q`
 *   - ldu mr: `ldu q,d(p); mr p,q`, which also writes p + d to p before
 *             the mr replaces it
 * Each loop then runs bdnz, so each load waits for the one before it.
 * Each loop chases its ring 1 << 14 times a run; earlier runs leave the
 * ring in the L1.
 *
 *   loop  body    offset  skew  d   sector offset
 *   0     ld mr   90      2     88  26
 *   1     ldu mr  90      2     88  26
 *   2     ld mr   91      3     88  27
 *   3     ldu mr  91      3     88  27
 *   4     ld mr   93      1     92  29
 *   5     ldu mr  93      1     92  29
 *   6     ld mr   94      2     92  30
 *   7     ldu mr  94      2     92  30
 *   8     ld mr   95      3     92  31
 *   9     ldu mr  95      3     92  31
 *
 * Payload: big-endian u64 words. For loop L:
 *   2L, 2L + 1   the smallest and the largest time-base delta of REPS runs
 *   32 + L       the effective address of the loop's slot
 *   48 + L       the loop's iterations a run
 * Word 64: the sum of every chase's final pointer (keeps each loop live).
 * Word 65: REPS. Word 66: 0x50505355 ("PPSU"): the probe wrote every word.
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
 * node's address plus `skew`, big-endian. */
static void link_ring(unsigned char *slot, unsigned at, unsigned skew)
{
    unsigned i, b;
    for (i = 0; i < NODES; i++) {
        unsigned next = ((i + 1) % NODES) * NODE;
        u64 link = EA(slot + next) + skew;
        unsigned char *to = slot + i * NODE + at;
        for (b = 0; b < 8; b++)
            to[b] = (unsigned char)(link >> (8 * (7 - b)));
    }
}

#define LOOP_BEGIN "mtctr %[n]\n" ".p2align 5\n" "1:\n"
#define LOOP_END   "bdnz 1b\n"

/* A chase of `OP q,D(p); mr p,q`, with OP ld or ldu. */
#define CHASE_MR(OP, D)                                                    \
    static u64 __attribute__((noinline)) chase_##OP##_mr_##D(u64 p,       \
                                                             u64 n)       \
    {                                                                      \
        u64 q = 0;                                                         \
        u64 t0 = timebase();                                               \
        __asm__ volatile (                                                 \
            LOOP_BEGIN #OP " %[q]," #D "(%[p])\n" "mr %[p],%[q]\n"         \
            LOOP_END                                                       \
            : [p] "+b"(p), [q] "=&r"(q) : [n] "r"(n) : "ctr", "memory");   \
        t0 = timebase() - t0;                                              \
        sink += p + q;                                                     \
        return t0;                                                         \
    }

CHASE_MR(ld, 88)
CHASE_MR(ld, 92)
CHASE_MR(ldu, 88)
CHASE_MR(ldu, 92)

struct loop {
    u64 (*run)(u64, u64);
    unsigned off;
    unsigned skew;
};

static const struct loop LOOP[LOOPS] = {
    { chase_ld_mr_88, 90, 2 },
    { chase_ldu_mr_88, 90, 2 },
    { chase_ld_mr_88, 91, 3 },
    { chase_ldu_mr_88, 91, 3 },
    { chase_ld_mr_92, 93, 1 },
    { chase_ldu_mr_92, 93, 1 },
    { chase_ld_mr_92, 94, 2 },
    { chase_ldu_mr_92, 94, 2 },
    { chase_ld_mr_92, 95, 3 },
    { chase_ldu_mr_92, 95, 3 },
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
        link_ring(slot, lp->off, lp->skew);
        for (r = 0; r < REPS; r++) {
            u64 t = lp->run(EA(slot) + lp->skew, ITER);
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
    put(66, 0x50505355ull);

    cgov_write_frame(out, PAYLOAD);
    return 0;
}
