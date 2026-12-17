/* PPU probe: whether a load that misses the L1 waits for the turns of a
 * burst of touches of memory lines. Each pass sends one touch or eight,
 * then 0 to 512 independent instructions, then one load that misses
 * the L1: a load of an L2 line in another set, a load of a memory line
 * in another set, or a load of an L2 line in the set of the first
 * touch. Each loop runs a fixed body ITER times between two time-base
 * reads, REPS times, and records the smallest and the largest delta.
 * The loop branch is bdnz.
 *
 * The L1 picks a line's set from address bits 7 to 12 and the L2 from
 * bits 7 to 15. A user page is 64 KB or 1 MB, so the effective and the
 * real address agree in those bits. Every buffer is 64 KB aligned. The
 * data ERAT translates 4 KB blocks in 32 classes of 2 ways, by block
 * number; a 64 KB aligned buffer starts at an even class.
 *
 *   H       one line of the 136 KB buffer A, in L1 set 37. Every pass
 *           loads it, so each load of H hits the L1.
 *   Q       16 lines of A, 8 KB apart, in L1 set 41. A load of the
 *           next one misses the L1 and hits the L2. Q and H lie in the
 *           odd 4 KB blocks of A, one in each of 16 odd ERAT classes,
 *           so every load of them hits the ERAT.
 *   O       an 8 MB ring of 8 KB steps, 32 KB past the start of the
 *           buffer B. Each pass takes the next step: its touches go to
 *           lines 0, 2, ..., 14 of the step's first 4 KB block, L1
 *           sets 0 to 14, and each reaches memory. The first touch
 *           misses the ERAT; the loads below hit it.
 *   M       line 17 of the step's block, in L1 set 17, which no touch
 *           uses. A load of it reaches memory.
 *   R       line 0 of the step four passes back, in L1 set 0, the set
 *           of the first touch. Since its touch, set 0 has taken eight
 *           other lines, more than its 4 ways, so a load of it misses
 *           the L1 and hits the L2. Its block, four steps back, is still in the ERAT.
 *
 * r12 is the chain: r10 holds A + 640, each line holds zero, and each
 * load is followed by `add 12,10,11`, so r12 stays A + 640 and the next
 * load's address waits for the one before.
 *
 *   P     = ld 11,4096(12); add 12,10,11                    H
 *   S     = add 26,28,27; addi 27,27,8192; rlwinm 27,27,0,9,31
 *   T1    = S; dcbt 26,16; 7 x nop
 *   T8    = S; dcbt 26,16; dcbt 26,17; ... dcbt 26,23
 *           (r16 to r23 hold 0, 256, ..., 1792)
 *   LQ    = ldx 11,12,14; add 12,10,11;
 *           addi 14,14,8192; rlwinm 14,14,0,15,31           Q
 *   LM    = ld 11,2176(26); add 12,10,11                    M
 *   LR    = ld 11,-32768(26); add 12,10,11                  R
 *   I(n)  = n x addi 9,8,1                                  (independent)
 *   W(k)  = k x mulld 12,12,15                              (r15 = 1)
 *
 *   body
 *   0   P T1 LQ W(80)
 *   1   P T8 LQ W(80)
 *   2   P T1 I(32) LQ W(80)
 *   3   P T8 I(32) LQ W(80)
 *   4   P T1 I(128) LQ W(80)
 *   5   P T8 I(128) LQ W(80)
 *   6   P T1 I(512) LQ W(80)
 *   7   P T8 I(512) LQ W(80)
 *   8   P T1 LM W(80)
 *   9   P T8 LM W(80)
 *   10  P T1 I(128) LM W(80)
 *   11  P T8 I(128) LM W(80)
 *   12  P T1 LR W(80)
 *   13  P T8 LR W(80)
 *   14  P T1 I(128) LR W(80)
 *   15  P T8 I(128) LR W(80)
 *   16  P T1 W(80)
 *   17  P T8 W(80)
 *
 * Each odd body is the even body before it with seven more touches.
 * Loop b runs body b in round 0, and loop 18 + b runs it in round 1.
 * Round 0 runs loops 0 to 17 in order, then round 1 runs loops 35 down
 * to 18.
 *
 * The offsets carry over from run to run.
 *
 * Payload: big-endian u64 words. Loop i's smallest delta is word 2i and
 * its largest word 2i + 1.
 *   word
 *  72  the low 16 bits of the two buffers' addresses, ORed (0)
 *  73  REPS
 *  74  log2 of ITER
 *  75  0x50504c4d ("PPLM"): the probe wrote every word
 */

#include <sys/process.h>
#include <sys/tty.h>

#include "cgov_lv2.h"
#include "cgov_ppu.h"
#include "cgov_out.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define BODIES    18
#define LOOPS     (2 * BODIES)
#define WORDS     (2 * LOOPS + 4)
#define PAYLOAD   (WORDS * 8)
#define REPS      9
#define ITER_LOG2 12

#define A_BYTES   (136u * 1024u)
#define O_OFF     (32u * 1024u)
#define B_BYTES   (8u * 1024u * 1024u + 64u * 1024u)

static volatile unsigned char out[PAYLOAD] __attribute__((aligned(128)));

static unsigned char a_buf[A_BYTES] __attribute__((aligned(65536)));
static unsigned char b_buf[B_BYTES] __attribute__((aligned(65536)));
static u64 q_off = 4608;
static u64 o_off;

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
#define S  "add 26,28,27\n" "addi 27,27,8192\n" "rlwinm 27,27,0,9,31\n"
/* dcbt r26,r16 */
#define T1 S ".long 0x7c1a822c\n" ".rept 7\n" "nop\n" ".endr\n"
/* dcbt r26,r16 .. dcbt r26,r23 */
#define T8 S                                                       \
    ".long 0x7c1a822c\n" ".long 0x7c1a8a2c\n"                      \
    ".long 0x7c1a922c\n" ".long 0x7c1a9a2c\n"                      \
    ".long 0x7c1aa22c\n" ".long 0x7c1aaa2c\n"                      \
    ".long 0x7c1ab22c\n" ".long 0x7c1aba2c\n"
#define LQ "ldx 11,12,14\n" "add 12,10,11\n" \
           "addi 14,14,8192\n" "rlwinm 14,14,0,15,31\n"
#define LM "ld 11,2176(26)\n" "add 12,10,11\n"
#define LR "ld 11,-32768(26)\n" "add 12,10,11\n"
#define I(n) ".rept " #n "\n" "addi 9,8,1\n" ".endr\n"
#define W(k) ".rept " #k "\n" "mulld 12,12,15\n" ".endr\n"

#define PROBE(name, body)                                          \
    static u64 __attribute__((noinline)) name(u64 n)               \
    {                                                              \
        register u64 any __asm__("8") = 0;                         \
        register u64 base __asm__("10") = EA(a_buf) + 640;         \
        register u64 p __asm__("12") = EA(a_buf) + 640;            \
        register u64 qo __asm__("14") = q_off;                     \
        register u64 one __asm__("15") = 1;                        \
        register u64 k0 __asm__("16") = 0;                         \
        register u64 k1 __asm__("17") = 256;                       \
        register u64 k2 __asm__("18") = 512;                       \
        register u64 k3 __asm__("19") = 768;                       \
        register u64 k4 __asm__("20") = 1024;                      \
        register u64 k5 __asm__("21") = 1280;                      \
        register u64 k6 __asm__("22") = 1536;                      \
        register u64 k7 __asm__("23") = 1792;                      \
        register u64 oo __asm__("27") = o_off;                     \
        register u64 ob __asm__("28") = EA(b_buf) + O_OFF;         \
        u64 t0 = timebase();                                       \
        __asm__ volatile (                                         \
            LOOP_BEGIN body LOOP_END                               \
            : "+r"(p), "+r"(qo), "+r"(oo)                          \
            : [n] "r"(n), "r"(any), "r"(base), "r"(one), "r"(k0),  \
              "r"(k1), "r"(k2), "r"(k3), "r"(k4), "r"(k5),         \
              "r"(k6), "r"(k7), "r"(ob)                            \
            : "r9", "r11", "r26", "ctr", "memory");                \
        q_off = qo;                                                \
        o_off = oo;                                                \
        return timebase() - t0;                                    \
    }

PROBE(body_0,  P T1 LQ W(80))
PROBE(body_1,  P T8 LQ W(80))
PROBE(body_2,  P T1 I(32) LQ W(80))
PROBE(body_3,  P T8 I(32) LQ W(80))
PROBE(body_4,  P T1 I(128) LQ W(80))
PROBE(body_5,  P T8 I(128) LQ W(80))
PROBE(body_6,  P T1 I(512) LQ W(80))
PROBE(body_7,  P T8 I(512) LQ W(80))
PROBE(body_8,  P T1 LM W(80))
PROBE(body_9,  P T8 LM W(80))
PROBE(body_10, P T1 I(128) LM W(80))
PROBE(body_11, P T8 I(128) LM W(80))
PROBE(body_12, P T1 LR W(80))
PROBE(body_13, P T8 LR W(80))
PROBE(body_14, P T1 I(128) LR W(80))
PROBE(body_15, P T8 I(128) LR W(80))
PROBE(body_16, P T1 W(80))
PROBE(body_17, P T8 W(80))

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
    RUN(0, 12); RUN(0, 13); RUN(0, 14); RUN(0, 15);
    RUN(0, 16); RUN(0, 17);

    RUN(1, 17); RUN(1, 16);
    RUN(1, 15); RUN(1, 14); RUN(1, 13); RUN(1, 12);
    RUN(1, 11); RUN(1, 10); RUN(1, 9); RUN(1, 8);
    RUN(1, 7); RUN(1, 6); RUN(1, 5); RUN(1, 4);
    RUN(1, 3); RUN(1, 2); RUN(1, 1); RUN(1, 0);

    put(2 * LOOPS, (EA(a_buf) | EA(b_buf)) & 0xFFFFull);
    put(2 * LOOPS + 1, REPS);
    put(2 * LOOPS + 2, ITER_LOG2);
    put(2 * LOOPS + 3, 0x50504c4dull);

    cgov_write_frame(out, PAYLOAD);
    return 0;
}
