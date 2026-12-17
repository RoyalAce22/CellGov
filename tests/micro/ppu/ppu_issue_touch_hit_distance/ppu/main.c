/* PPU probe: whether a load that hits the L1 right after a touch of a
 * memory line in its set waits longer than one a few instructions
 * later, and whether a second hit or a touch of an L2 line waits too.
 * In the ppu_issue_touch_set_hit_wait capture (REPS 5), the touch adds
 * 43 cycles when the hit follows it at once, and 28 to 34 with 1 to 16
 * multiplies between. This probe repeats those bodies with nops or one
 * multiply between, in two rounds in opposite orders. Each loop runs a
 * fixed body ITER times between two time-base reads, REPS times, and
 * records the smallest and the largest delta. The loop branch is bdnz.
 *
 * The L1 picks a line's set from address bits 7 to 12 and the L2 from
 * bits 7 to 15. A user page is 64 KB or 1 MB, so the effective and the
 * real address agree in those bits. Every buffer is 64 KB aligned.
 *
 *   H       one line of the 520 KB buffer A, in L1 set 37. Every pass
 *           loads it twice or more, so each load of H hits the L1.
 *   L       32 lines of A, 8 KB apart, past its first 256 KB, in L1
 *           set 37. A touch of the next one misses the L1 and hits the
 *           L2.
 *   S       lines of an 8 MB buffer 64 KB apart, in L1 set 37 and an L2
 *           set no other line here uses. Each touch reaches memory.
 *
 * r12 is the chain: r10 holds A + 640, each line holds zero, and each
 * load is followed by `add 12,10,11`, so r12 stays A + 640 and the next
 * load's address waits for the one before.
 *
 *   P     = ld 11,4096(12); add 12,10,11                    H
 *   TS    = dcbt 24,25; addis 25,25,1; rlwinm 25,25,0,9,31
 *   TN    = TS with nop for the dcbt
 *   TL    = dcbt 26,29; addi 29,29,8192; rlwinm 29,29,0,14,31
 *           (r26 = A + 640 + 256 KB + 4096)
 *   TLN   = TL with nop for the dcbt
 *   M(k)  = k x mulld 9,9,15: independent of the chain
 *   N(k)  = k x nop
 *   W(k)  = k x mulld 12,12,15                              (r15 = 1)
 *
 *   body
 *   0   P TN P W(40)
 *   1   P TS P W(40)
 *   2   P TN N(1) P W(40)
 *   3   P TS N(1) P W(40)
 *   4   P TN N(2) P W(40)
 *   5   P TS N(2) P W(40)
 *   6   P TN M(1) P W(40)
 *   7   P TS M(1) P W(40)
 *   8   P TN P P W(40)
 *   9   P TS P P W(40)
 *   10  P TLN P W(40)
 *   11  P TL P W(40)
 *
 * Loop b runs body b in round 0, and loop 12 + b runs it in round 1.
 * Round 0 runs loops 0 to 11 in order, then round 1 runs loops 23 down
 * to 12.
 *
 * The offsets carry over from run to run.
 *
 * Payload: big-endian u64 words. Loop i's smallest delta is word 2i and
 * its largest word 2i + 1.
 *   word
 *  48  the low 16 bits of the two buffers' addresses, ORed (0)
 *  49  REPS
 *  50  log2 of ITER
 *  51  0x50504844 ("PPHD"): the probe wrote every word
 */

#include <sys/process.h>
#include <sys/tty.h>

#include "cgov_lv2.h"
#include "cgov_ppu.h"
#include "cgov_out.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define BODIES    12
#define LOOPS     (2 * BODIES)
#define WORDS     (2 * LOOPS + 4)
#define PAYLOAD   (WORDS * 8)
#define REPS      9
#define ITER_LOG2 12

#define A_BYTES   (520u * 1024u)
#define S_OFF     (32u * 1024u + 37u * 128u)
#define S_BYTES   (8u * 1024u * 1024u + 64u * 1024u)

static volatile unsigned char out[PAYLOAD] __attribute__((aligned(128)));

static unsigned char a_buf[A_BYTES] __attribute__((aligned(65536)));
static unsigned char s_buf[S_BYTES] __attribute__((aligned(65536)));
static u64 l_off;
static u64 s_off;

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

#define P  "ld 11,4096(12)\n" "add 12,10,11\n"
/* dcbt r24,r25 */
#define TS ".long 0x7c18ca2c\n" "addis 25,25,1\n" "rlwinm 25,25,0,9,31\n"
#define TN "nop\n" "addis 25,25,1\n" "rlwinm 25,25,0,9,31\n"
/* dcbt r26,r29 */
#define TL ".long 0x7c1aea2c\n" "addi 29,29,8192\n" "rlwinm 29,29,0,14,31\n"
#define TLN "nop\n" "addi 29,29,8192\n" "rlwinm 29,29,0,14,31\n"
#define M(k) ".rept " #k "\n" "mulld 9,9,15\n" ".endr\n"
#define N(k) ".rept " #k "\n" "nop\n" ".endr\n"
#define W(k) ".rept " #k "\n" "mulld 12,12,15\n" ".endr\n"

#define PROBE(name, body)                                          \
    static u64 __attribute__((noinline)) name(u64 n)               \
    {                                                              \
        register u64 m __asm__("9") = 1;                           \
        register u64 base __asm__("10") = EA(a_buf) + 640;         \
        register u64 p __asm__("12") = EA(a_buf) + 640;            \
        register u64 one __asm__("15") = 1;                        \
        register u64 sb __asm__("24") = EA(s_buf) + S_OFF;         \
        register u64 so __asm__("25") = s_off;                     \
        register u64 lb __asm__("26") =                            \
            EA(a_buf) + 640 + 256u * 1024u + 4096;                 \
        register u64 lo __asm__("29") = l_off;                     \
        u64 t0 = timebase();                                       \
        __asm__ volatile (                                         \
            LOOP_BEGIN body LOOP_END                               \
            : "+r"(p), "+r"(m), "+r"(so), "+r"(lo)                 \
            : [n] "r"(n), "r"(base), "r"(one), "r"(sb), "r"(lb)    \
            : "r11", "ctr", "memory");                             \
        s_off = so;                                                \
        l_off = lo;                                                \
        return timebase() - t0;                                    \
    }

PROBE(body_0,  P TN P W(40))
PROBE(body_1,  P TS P W(40))
PROBE(body_2,  P TN N(1) P W(40))
PROBE(body_3,  P TS N(1) P W(40))
PROBE(body_4,  P TN N(2) P W(40))
PROBE(body_5,  P TS N(2) P W(40))
PROBE(body_6,  P TN M(1) P W(40))
PROBE(body_7,  P TS M(1) P W(40))
PROBE(body_8,  P TN P P W(40))
PROBE(body_9,  P TS P P W(40))
PROBE(body_10, P TLN P W(40))
PROBE(body_11, P TL P W(40))

/* Body b in round r. */
#define RUN(r, b) TIMED(BODIES * (r) + (b), body_##b(n))

int main(void)
{
    unsigned i;
    const u64 n = 1ull << ITER_LOG2;

    for (i = 0; i < PAYLOAD; i++)
        out[i] = 0;

    RUN(0, 0); RUN(0, 1); RUN(0, 2); RUN(0, 3);
    RUN(0, 4); RUN(0, 5); RUN(0, 6); RUN(0, 7);
    RUN(0, 8); RUN(0, 9); RUN(0, 10); RUN(0, 11);

    RUN(1, 11); RUN(1, 10); RUN(1, 9); RUN(1, 8);
    RUN(1, 7); RUN(1, 6); RUN(1, 5); RUN(1, 4);
    RUN(1, 3); RUN(1, 2); RUN(1, 1); RUN(1, 0);

    put(2 * LOOPS, (EA(a_buf) | EA(s_buf)) & 0xFFFFull);
    put(2 * LOOPS + 1, REPS);
    put(2 * LOOPS + 2, ITER_LOG2);
    put(2 * LOOPS + 3, 0x50504844ull);

    cgov_write_frame(out, PAYLOAD);
    return 0;
}
