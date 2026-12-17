/* PPU probe: whether what a touch of a memory line and a hit on the line
 * its reload will evict cost changes with the buffer that holds the
 * set's four lines, with the L2 sets of those lines, or from one round
 * of the loops to the next. Each loop runs a fixed body ITER times
 * between two time-base reads, REPS times, and records the smallest and
 * the largest delta. The loop branch is bdnz.
 *
 * The L1 picks a line's set from address bits 7 to 12 and the L2 from
 * bits 7 to 15. A user page is 64 KB or 1 MB, so the effective and the
 * real address agree in those bits. Every buffer is 64 KB aligned.
 *
 *   conflict  a 64 KB buffer. main writes word 0 of each of its lines
 *             in L1 set 37 before the first loop.
 *   r_buf     a 64 KB buffer that the probe never writes.
 *   B4'       a line of an 8 MB buffer in L1 set 37 and L2 set 293,
 *             64 KB apart from run to run. Each touch of it reaches
 *             memory.
 *
 * Each layout puts four lines L0..L3 in L1 set 37, 8 KB apart, at line
 * 37 of its buffer plus the offset below:
 *
 *   layout  buffer    offset  L2 sets of L0..L3
 *   0       conflict  32 KB   293 357 421 485   (B0..B3 of
 *                                                ppu_issue_victim_hit)
 *   1       conflict  0       37 101 165 229
 *   2       r_buf     0       37 101 165 229    (its R0..R3)
 *   3       r_buf     32 KB   293 357 421 485
 *
 * r10 = r12 = L0. Each line holds zero.
 *
 *   CHAIN = LD0 LD1 LD2 LD3
 *   LDk   = ld 11,8192k(12); add 12,10,11         Lk, on the chain
 *   T4    = dcbt r24,r25; addis 25,25,1; rlwinm 25,25,0,9,31   B4'
 *   TN    = T4 with nop for the dcbt
 *   W(k)  = k x mulld 12,12,15                    (r15 = 1)
 *   N(k)  = k x nop
 *
 *   body
 *   0   CHAIN TN N(2) W(56) LD0     no touch
 *   1   CHAIN T4 N(2) W(56) LD0     a touch, L0 loaded after its return
 *   2   CHAIN T4 LD0 W(56) LD0      and a hit on L0 before its return
 *   3   CHAIN T4 N(2) W(56) N(2)    a touch, no load of L0 after it
 *
 * Loop 4 x layout + body runs in round 0, and loop 16 + 4 x layout +
 * body runs the same body in round 1. Round 0 runs loops 0 to 15 in
 * order, then round 1 runs loops 31 down to 16.
 *
 * The buffers' offsets carry over from run to run.
 *
 * Payload: big-endian u64 words. Loop i's smallest delta is word 2i and
 * its largest word 2i + 1.
 *   word
 *  64  the low 16 bits of the three buffers' addresses, ORed (0)
 *  65  REPS
 *  66  log2 of ITER
 *  67  0x5050564c ("PPVL"): the probe wrote every word
 */

#include <sys/process.h>
#include <sys/tty.h>

#include "cgov_lv2.h"
#include "cgov_ppu.h"
#include "cgov_out.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define LOOPS     32
#define WORDS     (2 * LOOPS + 4)
#define PAYLOAD   (WORDS * 8)
#define REPS      9
#define ITER_LOG2 12

#define LINE      128
#define SET_OFF   (37u * LINE)
#define HIGH      (32u * 1024u)
#define B4_OFF    (32u * 1024u + SET_OFF)
#define BUF_BYTES (64u * 1024u)
#define B4_BYTES  (8u * 1024u * 1024u + 64u * 1024u)

static volatile unsigned char out[PAYLOAD] __attribute__((aligned(128)));

static unsigned char conflict[BUF_BYTES] __attribute__((aligned(65536)));
static unsigned char r_buf[BUF_BYTES] __attribute__((aligned(65536)));
static unsigned char b4_buf[B4_BYTES] __attribute__((aligned(65536)));
static u64 b4_off;

#define EA(p) ((u64)(unsigned long)(const void *)(p))

CGOV_DEFINE_PUT(out)

/* Run `expr`, one timed loop, REPS times; keep the smallest delta in
 * word 2 * loop and the largest in the word after it. */
#define TIMED(loop, expr)                              \
    do {                                               \
        u64 lo_ = ~0ull, hi_ = 0;                      \
        unsigned r_;                                   \
        for (r_ = 0; r_ < REPS; r_++) {                \
            u64 t_ = (expr);                           \
            if (t_ < lo_)                              \
                lo_ = t_;                              \
            if (t_ > hi_)                              \
                hi_ = t_;                              \
        }                                              \
        put(2 * (loop), lo_);                          \
        put(2 * (loop) + 1, hi_);                      \
    } while (0)

#define LOOP_BEGIN "mtctr %[n]\n" ".p2align 5\n" "1:\n"
#define LOOP_END   "bdnz 1b\n"

#define LD0 "ld 11,0(12)\n"     "add 12,10,11\n"
#define LD1 "ld 11,8192(12)\n"  "add 12,10,11\n"
#define LD2 "ld 11,16384(12)\n" "add 12,10,11\n"
#define LD3 "ld 11,24576(12)\n" "add 12,10,11\n"
#define CHAIN LD0 LD1 LD2 LD3
/* dcbt r24,r25 */
#define T4 ".long 0x7c18ca2c\n" "addis 25,25,1\n" "rlwinm 25,25,0,9,31\n"
#define TN "nop\n" "addis 25,25,1\n" "rlwinm 25,25,0,9,31\n"
#define W(k) ".rept " #k "\n" "mulld 12,12,15\n" ".endr\n"
#define N(k) ".rept " #k "\n" "nop\n" ".endr\n"

#define BODY0 CHAIN TN N(2) W(56) LD0
#define BODY1 CHAIN T4 N(2) W(56) LD0
#define BODY2 CHAIN T4 LD0 W(56) LD0
#define BODY3 CHAIN T4 N(2) W(56) N(2)

#define PROBE_AT(name, base, body)                                 \
    static u64 __attribute__((noinline)) name(u64 n)               \
    {                                                              \
        register u64 b0 __asm__("10") = (base);                    \
        register u64 p __asm__("12") = (base);                     \
        register u64 one __asm__("15") = 1;                        \
        register u64 b4 __asm__("24") = EA(b4_buf) + B4_OFF;       \
        register u64 b4o __asm__("25") = b4_off;                   \
        u64 t0 = timebase();                                       \
        __asm__ volatile (                                         \
            LOOP_BEGIN body LOOP_END                               \
            : "+r"(p), "+r"(b4o)                                   \
            : [n] "r"(n), "r"(b0), "r"(one), "r"(b4)               \
            : "r11", "ctr", "memory");                             \
        b4_off = b4o;                                              \
        return timebase() - t0;                                    \
    }

#define LAYOUT(l, base)                     \
    PROBE_AT(loop_##l##_0, base, BODY0)     \
    PROBE_AT(loop_##l##_1, base, BODY1)     \
    PROBE_AT(loop_##l##_2, base, BODY2)     \
    PROBE_AT(loop_##l##_3, base, BODY3)

LAYOUT(0, EA(conflict) + HIGH + SET_OFF)
LAYOUT(1, EA(conflict) + SET_OFF)
LAYOUT(2, EA(r_buf) + SET_OFF)
LAYOUT(3, EA(r_buf) + HIGH + SET_OFF)

/* Body b of layout l, in round r. */
#define RUN(r, l, b) TIMED(16 * (r) + 4 * (l) + (b), loop_##l##_##b(n))

int main(void)
{
    unsigned i;
    const u64 n = 1ull << ITER_LOG2;

    for (i = 0; i < PAYLOAD; i++)
        out[i] = 0;
    for (i = 0; i < 8; i++)
        *(volatile u64 *)(unsigned long)(EA(conflict) + SET_OFF + 8192u * i) = 0;

    RUN(0, 0, 0); RUN(0, 0, 1); RUN(0, 0, 2); RUN(0, 0, 3);
    RUN(0, 1, 0); RUN(0, 1, 1); RUN(0, 1, 2); RUN(0, 1, 3);
    RUN(0, 2, 0); RUN(0, 2, 1); RUN(0, 2, 2); RUN(0, 2, 3);
    RUN(0, 3, 0); RUN(0, 3, 1); RUN(0, 3, 2); RUN(0, 3, 3);

    RUN(1, 3, 3); RUN(1, 3, 2); RUN(1, 3, 1); RUN(1, 3, 0);
    RUN(1, 2, 3); RUN(1, 2, 2); RUN(1, 2, 1); RUN(1, 2, 0);
    RUN(1, 1, 3); RUN(1, 1, 2); RUN(1, 1, 1); RUN(1, 1, 0);
    RUN(1, 0, 3); RUN(1, 0, 2); RUN(1, 0, 1); RUN(1, 0, 0);

    put(2 * LOOPS, (EA(conflict) | EA(r_buf) | EA(b4_buf)) & 0xFFFFull);
    put(2 * LOOPS + 1, REPS);
    put(2 * LOOPS + 2, ITER_LOG2);
    put(2 * LOOPS + 3, 0x5050564cull);

    cgov_write_frame(out, PAYLOAD);
    return 0;
}
