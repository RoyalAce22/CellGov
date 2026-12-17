/* PPU probe: how long a load that hits the L1 waits after a touch of
 * another line of its L1 set. In the ppu_issue_touch_load_wait capture,
 * such a load waits about 80 cycles after a touch of a memory line, and
 * a load after a touch in another set waits for nothing. This probe
 * times the wait against the distance from the touch, against a touch
 * of an L2 line, and for a second hit. Each loop runs a fixed body ITER
 * times between two time-base reads, REPS times, and records the
 * smallest and the largest delta. The loop branch is bdnz.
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
 *   M(k)  = k x mulld 9,9,15: independent of the chain; each holds the
 *           fixed-point unit, so P issues later
 *   W(k)  = k x mulld 12,12,15                              (r15 = 1)
 *
 *   loop
 *   0   P TN P W(40)
 *   1   P TS P W(40)
 *   2   P TN M(1) P W(40)
 *   3   P TS M(1) P W(40)
 *   4   P TN M(2) P W(40)
 *   5   P TS M(2) P W(40)
 *   6   P TN M(4) P W(40)
 *   7   P TS M(4) P W(40)
 *   8   P TN M(8) P W(40)
 *   9   P TS M(8) P W(40)
 *   10  P TN M(16) P W(40)
 *   11  P TS M(16) P W(40)
 *   12  P TL P W(40)
 *   13  P TS P P W(40)
 *   14  P TN P P W(40)
 *
 * The offsets carry over from run to run.
 *
 * Payload: big-endian u64 words. Loop i's smallest delta is word 2i and
 * its largest word 2i + 1.
 *   word
 *  30  the low 16 bits of the two buffers' addresses, ORed (0)
 *  31  REPS
 *  32  log2 of ITER
 *  33  0x50505357 ("PPSW"): the probe wrote every word
 */

#include <sys/process.h>
#include <sys/tty.h>

#include "cgov_lv2.h"
#include "cgov_ppu.h"
#include "cgov_out.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define LOOPS     15
#define WORDS     (2 * LOOPS + 4)
#define PAYLOAD   (WORDS * 8)
#define REPS      5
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
#define M(k) ".rept " #k "\n" "mulld 9,9,15\n" ".endr\n"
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

PROBE(loop_none,     P TN P W(40))
PROBE(loop_set,      P TS P W(40))
PROBE(loop_none_m1,  P TN M(1) P W(40))
PROBE(loop_set_m1,   P TS M(1) P W(40))
PROBE(loop_none_m2,  P TN M(2) P W(40))
PROBE(loop_set_m2,   P TS M(2) P W(40))
PROBE(loop_none_m4,  P TN M(4) P W(40))
PROBE(loop_set_m4,   P TS M(4) P W(40))
PROBE(loop_none_m8,  P TN M(8) P W(40))
PROBE(loop_set_m8,   P TS M(8) P W(40))
PROBE(loop_none_m16, P TN M(16) P W(40))
PROBE(loop_set_m16,  P TS M(16) P W(40))
PROBE(loop_l2,       P TL P W(40))
PROBE(loop_set_two,  P TS P P W(40))
PROBE(loop_none_two, P TN P P W(40))

int main(void)
{
    unsigned i;
    const u64 n = 1ull << ITER_LOG2;

    for (i = 0; i < PAYLOAD; i++)
        out[i] = 0;

    TIMED(0, loop_none(n));
    TIMED(1, loop_set(n));
    TIMED(2, loop_none_m1(n));
    TIMED(3, loop_set_m1(n));
    TIMED(4, loop_none_m2(n));
    TIMED(5, loop_set_m2(n));
    TIMED(6, loop_none_m4(n));
    TIMED(7, loop_set_m4(n));
    TIMED(8, loop_none_m8(n));
    TIMED(9, loop_set_m8(n));
    TIMED(10, loop_none_m16(n));
    TIMED(11, loop_set_m16(n));
    TIMED(12, loop_l2(n));
    TIMED(13, loop_set_two(n));
    TIMED(14, loop_none_two(n));

    put(2 * LOOPS, (EA(a_buf) | EA(s_buf)) & 0xFFFFull);
    put(2 * LOOPS + 1, REPS);
    put(2 * LOOPS + 2, ITER_LOG2);
    put(2 * LOOPS + 3, 0x50505357ull);

    cgov_write_frame(out, PAYLOAD);
    return 0;
}
