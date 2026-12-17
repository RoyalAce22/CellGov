/* PPU probe: what an stwu costs when its bytes cross from one 32-byte L1
 * sector into the next inside one 128-byte line, when the instruction
 * after it does not read the register it updates, at the sector offsets
 * 29 to 31, beside an stwx at the same offsets and the stwu loop that
 * ppu_issue_sector_cross_store_dforms times, `stwu; addi p,p,-d`, at the
 * offsets it did not time. One thread; no LV2 call before the result
 * frame.
 *
 * Each loop gets its own 1024 bytes of `pool`, warm in the L1 after the
 * first pass, and runs its body and bdnz a fixed number of times a run.
 * The store's data is a fixed register, so no iteration waits on
 * another's result. The bodies:
 *   - CHAIN: eight times `stwu v,128(p)` and then `addi q,q,1`, the
 *            first four with 128 and the last four with -128, so p
 *            climbs four lines and comes back to its start. Each
 *            `addi` reads q alone.
 *   - INDEX: eight times `stwx v,p,o` and then `addi q,q,1`, with p the
 *            line and o the sector offset.
 *   - DU:    `stwu v,d(p); addi p,p,-d`, so p comes back to the line.
 * A CHAIN loop's p starts at its line plus the sector offset, and every
 * store of a CHAIN or INDEX loop lies at that sector offset in a line.
 *
 *   loop  body   sector offset  stores an iteration  bytes
 *   0     CHAIN  16             8                    one sector
 *   1     CHAIN  29             8                    two sectors, a halfword across both
 *   2     CHAIN  30             8                    two sectors, a halfword across both
 *   3     CHAIN  31             8                    two sectors, a halfword across both
 *   4     INDEX  16             8                    one sector
 *   5     INDEX  29             8                    two sectors, a halfword across both
 *   6     INDEX  30             8                    two sectors, a halfword across both
 *   7     INDEX  31             8                    two sectors, a halfword across both
 *   8     DU     16             1                    one sector
 *   9     DU     30             1                    two sectors, a halfword across both
 *   10    DU     31             1                    two sectors, a halfword across both
 *
 * Payload: big-endian u64 words. For loop L:
 *   2L, 2L + 1   the smallest and the largest time-base delta of REPS runs
 *   24 + L       the effective address of the loop's line
 *   40 + L       the loop's iterations a run
 * Word 56: the sum of the loops' lines' first doublewords (keeps each
 * loop live).
 * Word 57: REPS. Word 58: 0x50505369 ("PPSi"): the probe wrote every word.
 */

#include <sys/process.h>
#include <sys/tty.h>

#include "cgov_lv2.h"
#include "cgov_ppu.h"
#include "cgov_out.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define LOOPS   11
#define WORDS   59
#define PAYLOAD (WORDS * 8)
#define REPS    8

#define LINE    128
#define SPAN    1024
#define ITER_8  (1u << 12)
#define ITER_1  (1u << 15)

static volatile unsigned char out[PAYLOAD] __attribute__((aligned(128)));
static volatile u64 sink;
static unsigned char pool[LOOPS][SPAN] __attribute__((aligned(128)));

#define EA(p) ((u64)(unsigned long)(const void *)(p))

CGOV_DEFINE_PUT(out)

#define LOOP_BEGIN "mtctr %[n]\n" ".p2align 5\n" "1:\n"
#define LOOP_END   "bdnz 1b\n"

#define UP   "stwu %[v],128(%[p])\n" "addi %[q],%[q],1\n"
#define DOWN "stwu %[v],-128(%[p])\n" "addi %[q],%[q],1\n"

static u64 __attribute__((noinline)) chain_loop(u64 p, u64 o, u64 n)
{
    u64 v = 0x0102030405060708ull;
    u64 q = 0;
    u64 t0 = timebase();
    (void)o;
    __asm__ volatile (
        LOOP_BEGIN UP UP UP UP DOWN DOWN DOWN DOWN LOOP_END
        : [p] "+b"(p), [q] "+b"(q) : [v] "r"(v), [n] "r"(n)
        : "ctr", "memory");
    t0 = timebase() - t0;
    sink = q;
    return t0;
}

#define IDX "stwx %[v],%[p],%[o]\n" "addi %[q],%[q],1\n"

static u64 __attribute__((noinline)) index_loop(u64 p, u64 o, u64 n)
{
    u64 v = 0x0102030405060708ull;
    u64 q = 0;
    u64 t0 = timebase();
    __asm__ volatile (
        LOOP_BEGIN IDX IDX IDX IDX IDX IDX IDX IDX LOOP_END
        : [q] "+b"(q) : [p] "b"(p), [o] "r"(o), [v] "r"(v), [n] "r"(n)
        : "ctr", "memory");
    t0 = timebase() - t0;
    sink = q;
    return t0;
}

#define DU_LOOP(NAME, D)                                                   \
static u64 __attribute__((noinline)) NAME(u64 p, u64 o, u64 n)            \
{                                                                          \
    u64 v = 0x0102030405060708ull;                                         \
    u64 t0 = timebase();                                                   \
    (void)o;                                                               \
    __asm__ volatile (                                                     \
        LOOP_BEGIN "stwu %[v]," #D "(%[p])\n"                              \
        "addi %[p],%[p],-" #D "\n" LOOP_END                                \
        : [p] "+b"(p) : [v] "r"(v), [n] "r"(n) : "ctr", "memory");         \
    t0 = timebase() - t0;                                                  \
    return t0;                                                             \
}

DU_LOOP(du_16, 16)
DU_LOOP(du_30, 30)
DU_LOOP(du_31, 31)

struct loop {
    u64 (*run)(u64, u64, u64);
    unsigned start; /* added to the line for p */
    unsigned o;     /* the index register's value */
    unsigned iter;
};

static const struct loop LOOP[LOOPS] = {
    { chain_loop, 16, 0, ITER_8 },
    { chain_loop, 29, 0, ITER_8 },
    { chain_loop, 30, 0, ITER_8 },
    { chain_loop, 31, 0, ITER_8 },
    { index_loop, 0, 16, ITER_8 },
    { index_loop, 0, 29, ITER_8 },
    { index_loop, 0, 30, ITER_8 },
    { index_loop, 0, 31, ITER_8 },
    { du_16, 0, 0, ITER_1 },
    { du_30, 0, 0, ITER_1 },
    { du_31, 0, 0, ITER_1 },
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
            u64 t = lp->run(EA(line) + lp->start, lp->o, lp->iter);
            if (t < lo)
                lo = t;
            if (t > hi)
                hi = t;
        }
        put(2 * l, lo);
        put(2 * l + 1, hi);
        put(24 + l, EA(line));
        put(40 + l, lp->iter);
        for (i = 0; i < 8; i++)
            sum += line[i];
    }
    sink = sum;
    put(56, sum);
    put(57, REPS);
    put(58, 0x50505369ull);

    cgov_write_frame(out, PAYLOAD);
    return 0;
}
