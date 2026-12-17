/* PPU probe: what an ld, an ldx and an ldu cost when their bytes cross
 * from one 32-byte L1 sector into the next inside one 128-byte line, each
 * at the same offsets and in the same ring. One thread; no LV2 call
 * before the result frame.
 *
 * Each loop gets its own 16 KB slot of `pool`: a ring of 64 nodes. A node
 * is one line (128 bytes), or two lines (256 bytes) for loops 8 and 9.
 * Each node holds, at the loop's offset, the next node's address plus the
 * loop's skew, as a big-endian doubleword. The offset is in the node's
 * third sector (bytes 64 to 95) or reaches into its fourth. The chase
 * pointer p is a node's address plus the skew, so a DS-form displacement
 * of offset less skew (a multiple of 4) reaches the offset. The bodies:
 *   - ld:     `ld p,d(p)`
 *   - ldx:    `ldx p,p,o` with o = offset (skew 0)
 *   - ld mr:  `ld q,d(p); mr p,q`
 *   - ldu mr: `ldu q,d(p); mr p,q`, which also writes p + d to p before
 *             the mr replaces it
 * Each loop then runs bdnz, so each load waits for the one before it.
 * Each loop chases its ring 1 << 14 times a run; earlier runs leave the
 * ring in the L1.
 *
 *   loop  body    node  offset  skew  d   sector offset  bytes
 *   0     ld      128   80      0     80  16             one sector
 *   1     ldx     128   80      0     --  16             one sector
 *   2     ld      128   92      0     92  28             two sectors, each word in one
 *   3     ldx     128   92      0     --  28             two sectors, each word in one
 *   4     ld      128   89      1     88  25             two sectors, a word across both
 *   5     ldx     128   89      0     --  25             two sectors, a word across both
 *   6     ld      128   93      1     92  29             two sectors, a word across both
 *   7     ldx     128   93      0     --  29             two sectors, a word across both
 *   8     ld      256   92      0     92  28             two sectors, each word in one
 *   9     ldx     256   92      0     --  28             two sectors, each word in one
 *   10    ld mr   128   80      0     80  16             one sector
 *   11    ldu mr  128   80      0     80  16             one sector
 *   12    ld mr   128   92      0     92  28             two sectors, each word in one
 *   13    ldu mr  128   92      0     92  28             two sectors, each word in one
 *   14    ld mr   128   89      1     88  25             two sectors, a word across both
 *   15    ldu mr  128   89      1     88  25             two sectors, a word across both
 *
 * Payload: big-endian u64 words. For loop L:
 *   2L, 2L + 1   the smallest and the largest time-base delta of REPS runs
 *   32 + L       the effective address of the loop's slot
 *   48 + L       the loop's iterations a run
 * Word 64: the sum of every chase's final pointer (keeps each loop live).
 * Word 65: REPS. Word 66: 0x5050534C ("PPSL"): the probe wrote every word.
 */

#include <sys/process.h>
#include <sys/tty.h>

#include "cgov_lv2.h"
#include "cgov_ppu.h"
#include "cgov_out.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define LOOPS   16
#define WORDS   67
#define PAYLOAD (WORDS * 8)
#define REPS    8

#define NODES   64
#define SLOT    (NODES * 256)
#define ITER    (1u << 14)

static volatile unsigned char out[PAYLOAD] __attribute__((aligned(128)));
static volatile u64 sink;
static unsigned char pool[LOOPS][SLOT] __attribute__((aligned(128)));

#define EA(p) ((u64)(unsigned long)(const void *)(p))

CGOV_DEFINE_PUT(out)

/* Link the ring of `slot`: each node of `node` bytes holds, in 8 bytes at
 * `at`, the next node's address plus `skew`, big-endian. */
static void link_ring(unsigned char *slot, unsigned node, unsigned at,
                      unsigned skew)
{
    unsigned i, b;
    for (i = 0; i < NODES; i++) {
        unsigned next = ((i + 1) % NODES) * node;
        u64 link = EA(slot + next) + skew;
        unsigned char *to = slot + i * node + at;
        for (b = 0; b < 8; b++)
            to[b] = (unsigned char)(link >> (8 * (7 - b)));
    }
}

#define LOOP_BEGIN "mtctr %[n]\n" ".p2align 5\n" "1:\n"
#define LOOP_END   "bdnz 1b\n"

/* A chase of `ld p,D(p)`. */
#define CHASE_LD(D)                                                        \
    static u64 __attribute__((noinline)) chase_ld_##D(u64 p, u64 n)       \
    {                                                                      \
        u64 t0 = timebase();                                               \
        __asm__ volatile (                                                 \
            LOOP_BEGIN "ld %[p]," #D "(%[p])\n" LOOP_END                   \
            : [p] "+b"(p) : [n] "r"(n) : "ctr", "memory");                 \
        t0 = timebase() - t0;                                              \
        sink += p;                                                         \
        return t0;                                                         \
    }

/* A chase of `ldx p,p,o` with o = OFF. */
#define CHASE_LDX(OFF)                                                     \
    static u64 __attribute__((noinline)) chase_ldx_##OFF(u64 p, u64 n)    \
    {                                                                      \
        u64 o = OFF;                                                       \
        u64 t0 = timebase();                                               \
        __asm__ volatile (                                                 \
            LOOP_BEGIN "ldx %[p],%[p],%[o]\n" LOOP_END                     \
            : [p] "+b"(p) : [o] "r"(o), [n] "r"(n) : "ctr", "memory");     \
        t0 = timebase() - t0;                                              \
        sink += p;                                                         \
        return t0;                                                         \
    }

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

CHASE_LD(80)
CHASE_LD(88)
CHASE_LD(92)
CHASE_LDX(80)
CHASE_LDX(89)
CHASE_LDX(92)
CHASE_LDX(93)
CHASE_MR(ld, 80)
CHASE_MR(ld, 88)
CHASE_MR(ld, 92)
CHASE_MR(ldu, 80)
CHASE_MR(ldu, 88)
CHASE_MR(ldu, 92)

struct loop {
    u64 (*run)(u64, u64);
    unsigned node;
    unsigned off;
    unsigned skew;
};

static const struct loop LOOP[LOOPS] = {
    { chase_ld_80, 128, 80, 0 },
    { chase_ldx_80, 128, 80, 0 },
    { chase_ld_92, 128, 92, 0 },
    { chase_ldx_92, 128, 92, 0 },
    { chase_ld_88, 128, 89, 1 },
    { chase_ldx_89, 128, 89, 0 },
    { chase_ld_92, 128, 93, 1 },
    { chase_ldx_93, 128, 93, 0 },
    { chase_ld_92, 256, 92, 0 },
    { chase_ldx_92, 256, 92, 0 },
    { chase_ld_mr_80, 128, 80, 0 },
    { chase_ldu_mr_80, 128, 80, 0 },
    { chase_ld_mr_92, 128, 92, 0 },
    { chase_ldu_mr_92, 128, 92, 0 },
    { chase_ld_mr_88, 128, 89, 1 },
    { chase_ldu_mr_88, 128, 89, 1 },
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
        link_ring(slot, lp->node, lp->off, lp->skew);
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
    put(66, 0x5050534Cull);

    cgov_write_frame(out, PAYLOAD);
    return 0;
}
