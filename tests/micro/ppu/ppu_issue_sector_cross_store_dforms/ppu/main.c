/* PPU probe: what a store costs when its bytes cross from one 32-byte L1
 * sector into the next inside one 128-byte line, by form, each at the
 * same offsets and in the same program. One thread; no LV2 call before
 * the result frame.
 *
 * Each loop gets its own 128-byte line of `pool`, warm in the L1 after
 * the first store, and runs its store and bdnz 1 << 14 times a run. The
 * base p is the line plus a skew of 0 or 1 byte, because the DS field of
 * std and stdu holds only multiples of 4. The bodies:
 *   - D:   `<store> v,d(p)`
 *   - X:   `<store>x v,p,o` with o = d
 *   - DU:  `<store>u v,d(p); addi p,p,-d`
 *   - XU:  `<store>ux v,p,o; subf p,o,p` with o = d
 * so p comes back to the line plus the skew. The store's data is a fixed
 * register, so no iteration waits on another's result.
 *
 *   loop  store   form  d   skew  sector offset  bytes
 *   0     std     D     16  0     16             one sector
 *   1     stdx    X     16  0     16             one sector
 *   2     std     D     28  0     28             two sectors, each word in one
 *   3     stdx    X     28  0     28             two sectors, each word in one
 *   4     std     D     24  1     25             two sectors, a word across both
 *   5     stdx    X     24  1     25             two sectors, a word across both
 *   6     std     D     28  1     29             two sectors, a word across both
 *   7     stdx    X     28  1     29             two sectors, a word across both
 *   8     stdu    DU    28  0     28             two sectors, each word in one
 *   9     stdux   XU    28  0     28             two sectors, each word in one
 *   10    stdu    DU    24  1     25             two sectors, a word across both
 *   11    stdux   XU    24  1     25             two sectors, a word across both
 *   12    stw     D     29  0     29             two sectors, a halfword across both
 *   13    stwx    X     29  0     29             two sectors, a halfword across both
 *   14    stwu    DU    29  0     29             two sectors, a halfword across both
 *   15    sth     D     31  0     31             two sectors
 *   16    sthx    X     31  0     31             two sectors
 *   17    sthu    DU    31  0     31             two sectors
 *   18    stfd    D     28  0     28             two sectors, each word in one
 *   19    stfdx   X     28  0     28             two sectors, each word in one
 *   20    stfdu   DU    28  0     28             two sectors, each word in one
 *
 * Payload: big-endian u64 words. For loop L:
 *   2L, 2L + 1   the smallest and the largest time-base delta of REPS runs
 *   48 + L       the effective address of the loop's line
 *   72 + L       the loop's iterations a run
 * Word 96: the sum of the loops' lines' first doublewords (keeps each
 * loop live).
 * Word 97: REPS. Word 98: 0x50505364 ("PPSd"): the probe wrote every word.
 */

#include <sys/process.h>
#include <sys/tty.h>

#include "cgov_lv2.h"
#include "cgov_ppu.h"
#include "cgov_out.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define LOOPS   21
#define WORDS   99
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

/* A loop of `INSN v,D(p)`. */
#define D_LOOP(NAME, INSN, D, T, C, V)                                     \
static u64 __attribute__((noinline)) NAME(u64 p, u64 o, u64 n)            \
{                                                                          \
    T v = V;                                                               \
    u64 t0 = timebase();                                                   \
    (void)o;                                                               \
    __asm__ volatile (                                                     \
        LOOP_BEGIN INSN " %[v]," #D "(%[p])\n" LOOP_END                    \
        : : [p] "b"(p), [v] C(v), [n] "r"(n) : "ctr", "memory");           \
    t0 = timebase() - t0;                                                  \
    return t0;                                                             \
}

/* A loop of `INSN v,p,o`. */
#define X_LOOP(NAME, INSN, T, C, V)                                        \
static u64 __attribute__((noinline)) NAME(u64 p, u64 o, u64 n)            \
{                                                                          \
    T v = V;                                                               \
    u64 t0 = timebase();                                                   \
    __asm__ volatile (                                                     \
        LOOP_BEGIN INSN " %[v],%[p],%[o]\n" LOOP_END                       \
        : : [p] "b"(p), [o] "r"(o), [v] C(v), [n] "r"(n)                   \
        : "ctr", "memory");                                                \
    t0 = timebase() - t0;                                                  \
    return t0;                                                             \
}

/* A loop of `INSN v,D(p); addi p,p,-D`. */
#define DU_LOOP(NAME, INSN, D, T, C, V)                                    \
static u64 __attribute__((noinline)) NAME(u64 p, u64 o, u64 n)            \
{                                                                          \
    T v = V;                                                               \
    u64 t0 = timebase();                                                   \
    (void)o;                                                               \
    __asm__ volatile (                                                     \
        LOOP_BEGIN INSN " %[v]," #D "(%[p])\n"                             \
        "addi %[p],%[p],-" #D "\n" LOOP_END                                \
        : [p] "+b"(p) : [v] C(v), [n] "r"(n) : "ctr", "memory");           \
    t0 = timebase() - t0;                                                  \
    return t0;                                                             \
}

/* A loop of `INSN v,p,o; subf p,o,p`. */
#define XU_LOOP(NAME, INSN, T, C, V)                                       \
static u64 __attribute__((noinline)) NAME(u64 p, u64 o, u64 n)            \
{                                                                          \
    T v = V;                                                               \
    u64 t0 = timebase();                                                   \
    __asm__ volatile (                                                     \
        LOOP_BEGIN INSN " %[v],%[p],%[o]\n"                                \
        "subf %[p],%[o],%[p]\n" LOOP_END                                   \
        : [p] "+b"(p) : [o] "r"(o), [v] C(v), [n] "r"(n)                   \
        : "ctr", "memory");                                                \
    t0 = timebase() - t0;                                                  \
    return t0;                                                             \
}

D_LOOP(store_std_16, "std", 16, u64, "r", 0x0102030405060708ull)
D_LOOP(store_std_24, "std", 24, u64, "r", 0x0102030405060708ull)
D_LOOP(store_std_28, "std", 28, u64, "r", 0x0102030405060708ull)
X_LOOP(store_stdx, "stdx", u64, "r", 0x0102030405060708ull)
DU_LOOP(store_stdu_24, "stdu", 24, u64, "r", 0x0102030405060708ull)
DU_LOOP(store_stdu_28, "stdu", 28, u64, "r", 0x0102030405060708ull)
XU_LOOP(store_stdux, "stdux", u64, "r", 0x0102030405060708ull)
D_LOOP(store_stw_29, "stw", 29, u64, "r", 0x0102030405060708ull)
X_LOOP(store_stwx, "stwx", u64, "r", 0x0102030405060708ull)
DU_LOOP(store_stwu_29, "stwu", 29, u64, "r", 0x0102030405060708ull)
D_LOOP(store_sth_31, "sth", 31, u64, "r", 0x0102030405060708ull)
X_LOOP(store_sthx, "sthx", u64, "r", 0x0102030405060708ull)
DU_LOOP(store_sthu_31, "sthu", 31, u64, "r", 0x0102030405060708ull)
D_LOOP(store_stfd_28, "stfd", 28, double, "f", 1.5)
X_LOOP(store_stfdx, "stfdx", double, "f", 1.5)
DU_LOOP(store_stfdu_28, "stfdu", 28, double, "f", 1.5)

struct loop {
    u64 (*run)(u64, u64, u64);
    unsigned d;
    unsigned skew;
};

static const struct loop LOOP[LOOPS] = {
    { store_std_16, 16, 0 },
    { store_stdx, 16, 0 },
    { store_std_28, 28, 0 },
    { store_stdx, 28, 0 },
    { store_std_24, 24, 1 },
    { store_stdx, 24, 1 },
    { store_std_28, 28, 1 },
    { store_stdx, 28, 1 },
    { store_stdu_28, 28, 0 },
    { store_stdux, 28, 0 },
    { store_stdu_24, 24, 1 },
    { store_stdux, 24, 1 },
    { store_stw_29, 29, 0 },
    { store_stwx, 29, 0 },
    { store_stwu_29, 29, 0 },
    { store_sth_31, 31, 0 },
    { store_sthx, 31, 0 },
    { store_sthu_31, 31, 0 },
    { store_stfd_28, 28, 0 },
    { store_stfdx, 28, 0 },
    { store_stfdu_28, 28, 0 },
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
            u64 t = lp->run(EA(line) + lp->skew, lp->d, ITER);
            if (t < lo)
                lo = t;
            if (t > hi)
                hi = t;
        }
        put(2 * l, lo);
        put(2 * l + 1, hi);
        put(48 + l, EA(line));
        put(72 + l, ITER);
        for (i = 0; i < 8; i++)
            sum += line[i];
    }
    sink = sum;
    put(96, sum);
    put(97, REPS);
    put(98, 0x50505364ull);

    cgov_write_frame(out, PAYLOAD);
    return 0;
}
