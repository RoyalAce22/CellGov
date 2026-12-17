/* PPU probe: what a hit on a touch reload's victim line costs before the
 * reload returns, what a run of nops before a dependent multiply chain
 * costs, and where the cycles of a load-and-add link go. Each loop runs
 * a fixed body ITER times between two time-base reads, REPS times, and
 * records the smallest and the largest delta. The loop branch is bdnz.
 *
 * The L1 picks a line's set from address bits 7 to 12 and the L2 from
 * bits 7 to 15. A user page is 64 KB or 1 MB, so the effective and the
 * real address agree in those bits. Every buffer is 64 KB aligned.
 *
 *   B0..B7  eight lines of a 64 KB conflict buffer in L1 set 37: Bi is
 *           the buffer's line 37 plus 8 KB times (i + 4) mod 8, so B0 is
 *           at 32 KB and B4 to B7 sit below it. Word 0 of each holds
 *           zero, so `ld 11,k(12); add 12,10,11` loads one and keeps
 *           r12 = B0 (r10) dependent on the load. Word 1 of Bi holds the
 *           address of B(i+1 mod 8), and word 2 of B0 holds B0. Each Bi
 *           has an L2 set of its own.
 *   R0..R3  four lines of a 32 KB buffer in L1 set 37: Ri is the buffer's
 *           line 37 plus 8 KB times i, the layout of the
 *           ppu_issue_reload_return probe. Each holds zero.
 *   B4'     a line of an 8 MB buffer in the same L1 set, 64 KB apart from
 *           run to run, in the L2 set of B0. No R line uses that L2 set.
 *           Each touch of it reaches memory.
 *
 * A loop marked R runs with r10 = r12 = R0, so its LDk loads Rk.
 *
 *   CHAIN = 4 x (ld 11,8192k(12); add 12,10,11)       B0, B1, B2, B3
 *   T4    = dcbt r24,r25; addis 25,25,1; rlwinm 25,25,0,9,31   B4'
 *   LDk   = ld 11,8192k(12); add 12,10,11             Bk, on the chain
 *   I0    = ld 9,0(10)                                B0, off the chain
 *   W(k)  = k x mulld 12,12,15                        (r15 = 1)
 *   N(k)  = k x nop
 *   A     = add 12,12,14                              (r14 = 0)
 *   P     = ld 12,8(12)                               the pointer chase
 *
 *   loop
 *   0   CHAIN W(56) LD0
 *   1   CHAIN N(1) W(56) LD0
 *   2   CHAIN N(2) W(56) LD0
 *   3   CHAIN N(3) W(56) LD0
 *   4   CHAIN N(4) W(56) LD0
 *   5   CHAIN N(5) W(56) LD0
 *   6   CHAIN W(57) LD0
 *   7   CHAIN N(5) W(57) LD0
 *   8   CHAIN W(56) LD0 N(5)
 *   9   CHAIN T4 N(2) W(56) LD0
 *   10  CHAIN T4 LD0 W(56) LD0
 *   11  CHAIN T4 LD1 W(56) LD0
 *   12  CHAIN T4 LD3 W(56) LD0
 *   13  CHAIN T4 LD0 W(56) N(2)
 *   14  CHAIN T4 N(2) W(56) N(2)
 *   15  CHAIN T4 I0 N(1) W(56) LD0
 *   16  CHAIN T4 LD0 LD0 W(56) LD0
 *   17  CHAIN T4 N(3) W(56) LD0
 *   18  8 x LD0
 *   19  8 x (ld 12,16(12))                           B0 to B0
 *   20  8 x (ld 11,0(12); add 11,11,14; add 12,10,11)
 *   21  8 x (ld 11,0(12); N(1); add 12,10,11)
 *   22  8 x (ld 11,0(12); add 12,10,11; N(1))
 *   23  8 x (ld 11,0(12); N(2); add 12,10,11)
 *   24  8 x (ld 11,0(12); add 12,10,11; N(2))
 *   25  8 x A
 *   26  4 x (ld 11,0(12); mulld 11,11,15; add 12,10,11)
 *   27  LD0 LD1 ... LD7                               8 L2 hits
 *   28  8 x P                                          B0 to B7, 8 L2 hits
 *   29  LDk with N(4) between ld and add, k = 0 to 7
 *   30  4 x (LD0 LD1)                                  two lines, all hits
 *   31  R  CHAIN N(5) W(56) LD0
 *   32  R  CHAIN T4 N(2) W(56) LD0
 *   33  R  CHAIN T4 LD0 W(56) LD0
 *   34  R  CHAIN T4 LD1 W(56) LD0
 *   35  R  CHAIN T4 LD3 W(56) LD0
 *   36  R  CHAIN T4 LD0 W(56) N(2)
 *   37  R  CHAIN T4 N(2) W(56) N(2)
 *   38  R  CHAIN W(56) LD0
 *   39     LD0 T4 LD0 W(40)
 *   40     LD0 TN LD0 W(40)
 *   41  R  LD0 T4 LD0 W(40)
 *   42  R  LD0 TN LD0 W(40)
 *
 *   TN    = T4 with nop for the dcbt
 *
 * Loops 0 to 8 time the nops and the multiply count against the multiply
 * chain. Loops 9 to 17 hit B0, the line T4's reload will evict, or
 * another line of the set before T4's reload returns. Loops 18 to 26
 * time the parts of a load-and-add link on L1 hits, and loops 27 to 29
 * the same on L2 hits. Loops 31 to 38 repeat loops 5, 9 to 14 and 0 with
 * the R lines, and loops 39 to 42 time a hit on the line the pass loaded
 * last, right after a touch, in each layout.
 *
 * The buffers' offsets carry over from run to run.
 *
 * Payload: big-endian u64 words. Loop i's smallest delta is word 2i and
 * its largest word 2i + 1.
 *   word
 *  86  the low 16 bits of the three buffers' addresses, ORed (0)
 *  87  REPS
 *  88  log2 of ITER
 *  89  0x50505648 ("PPVH"): the probe wrote every word
 */

#include <sys/process.h>
#include <sys/tty.h>

#include "cgov_lv2.h"
#include "cgov_ppu.h"
#include "cgov_out.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define LOOPS     43
#define WORDS     (2 * LOOPS + 4)
#define PAYLOAD   (WORDS * 8)
#define REPS      5
#define ITER_LOG2 12

#define LINE      128
#define SET_OFF   (37u * LINE)
#define B0_OFF    (32u * 1024u + SET_OFF)
#define B4_OFF    (32u * 1024u + SET_OFF)
#define CONFLICT_BYTES (64u * 1024u)
#define R_BYTES   (32u * 1024u)
#define B4_BYTES  (8u * 1024u * 1024u + 64u * 1024u)

static volatile unsigned char out[PAYLOAD] __attribute__((aligned(128)));

static unsigned char conflict[CONFLICT_BYTES] __attribute__((aligned(65536)));
static unsigned char r_buf[R_BYTES] __attribute__((aligned(65536)));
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
#define LD4 "ld 11,-32768(12)\n" "add 12,10,11\n"
#define LD5 "ld 11,-24576(12)\n" "add 12,10,11\n"
#define LD6 "ld 11,-16384(12)\n" "add 12,10,11\n"
#define LD7 "ld 11,-8192(12)\n"  "add 12,10,11\n"
#define CHAIN LD0 LD1 LD2 LD3
/* dcbt r24,r25 */
#define T4 ".long 0x7c18ca2c\n" "addis 25,25,1\n" "rlwinm 25,25,0,9,31\n"
#define I0 "ld 9,0(10)\n"
#define W(k) ".rept " #k "\n" "mulld 12,12,15\n" ".endr\n"
#define N(k) ".rept " #k "\n" "nop\n" ".endr\n"
#define X8(s) s s s s s s s s
#define X4(s) s s s s
#define P "ld 12,8(12)\n"
/* LDk with four nops between the load and the add */
#define LN(d) "ld 11," #d "(12)\n" N(4) "add 12,10,11\n"

#define PROBE_AT(name, base, body)                                 \
    static u64 __attribute__((noinline)) name(u64 n)               \
    {                                                              \
        register u64 b0 __asm__("10") = (base);                    \
        register u64 p __asm__("12") = (base);                     \
        register u64 zero __asm__("14") = 0;                       \
        register u64 one __asm__("15") = 1;                        \
        register u64 b4 __asm__("24") = EA(b4_buf) + B4_OFF;       \
        register u64 b4o __asm__("25") = b4_off;                   \
        u64 t0 = timebase();                                       \
        __asm__ volatile (                                         \
            LOOP_BEGIN body LOOP_END                               \
            : "+r"(p), "+r"(b4o)                                   \
            : [n] "r"(n), "r"(b0), "r"(zero), "r"(one), "r"(b4)    \
            : "r9", "r11", "ctr", "memory");                       \
        b4_off = b4o;                                              \
        return timebase() - t0;                                    \
    }

#define PROBE(name, body) PROBE_AT(name, EA(conflict) + B0_OFF, body)
#define PROBE_R(name, body) PROBE_AT(name, EA(r_buf) + SET_OFF, body)
#define TN "nop\n" "addis 25,25,1\n" "rlwinm 25,25,0,9,31\n"

PROBE(loop_n0,     CHAIN W(56) LD0)
PROBE(loop_n1,      CHAIN N(1) W(56) LD0)
PROBE(loop_n2,      CHAIN N(2) W(56) LD0)
PROBE(loop_n3,      CHAIN N(3) W(56) LD0)
PROBE(loop_n4,      CHAIN N(4) W(56) LD0)
PROBE(loop_n5,      CHAIN N(5) W(56) LD0)
PROBE(loop_w57,     CHAIN W(57) LD0)
PROBE(loop_n5_w57,  CHAIN N(5) W(57) LD0)
PROBE(loop_n5_end,  CHAIN W(56) LD0 N(5))
PROBE(loop_after,   CHAIN T4 N(2) W(56) LD0)
PROBE(loop_hit0,    CHAIN T4 LD0 W(56) LD0)
PROBE(loop_hit1,    CHAIN T4 LD1 W(56) LD0)
PROBE(loop_hit3,    CHAIN T4 LD3 W(56) LD0)
PROBE(loop_hit0_no, CHAIN T4 LD0 W(56) N(2))
PROBE(loop_none_no, CHAIN T4 N(2) W(56) N(2))
PROBE(loop_off0,    CHAIN T4 I0 N(1) W(56) LD0)
PROBE(loop_hit00,   CHAIN T4 LD0 LD0 W(56) LD0)
PROBE(loop_after3,  CHAIN T4 N(3) W(56) LD0)
PROBE(loop_link,    X8(LD0))
PROBE(loop_chase,   X8("ld 12,16(12)\n"))
PROBE(loop_link_a,  X8("ld 11,0(12)\n" "add 11,11,14\n" "add 12,10,11\n"))
PROBE(loop_link_n1, X8("ld 11,0(12)\n" N(1) "add 12,10,11\n"))
PROBE(loop_link_1n, X8(LD0 N(1)))
PROBE(loop_link_n2, X8("ld 11,0(12)\n" N(2) "add 12,10,11\n"))
PROBE(loop_link_2n, X8(LD0 N(2)))
PROBE(loop_add,     X8("add 12,12,14\n"))
PROBE(loop_link_m,  X4("ld 11,0(12)\n" "mulld 11,11,15\n" "add 12,10,11\n"))
PROBE(loop_l2_link, LD0 LD1 LD2 LD3 LD4 LD5 LD6 LD7)
PROBE(loop_l2_chase, X8(P))
PROBE(loop_l2_n4,   LN(0) LN(8192) LN(16384) LN(24576)
                    LN(-32768) LN(-24576) LN(-16384) LN(-8192))
PROBE(loop_two,     X4(LD0 LD1))
PROBE_R(loop_r_n5,      CHAIN N(5) W(56) LD0)
PROBE_R(loop_r_after,   CHAIN T4 N(2) W(56) LD0)
PROBE_R(loop_r_hit0,    CHAIN T4 LD0 W(56) LD0)
PROBE_R(loop_r_hit1,    CHAIN T4 LD1 W(56) LD0)
PROBE_R(loop_r_hit3,    CHAIN T4 LD3 W(56) LD0)
PROBE_R(loop_r_hit0_no, CHAIN T4 LD0 W(56) N(2))
PROBE_R(loop_r_none_no, CHAIN T4 N(2) W(56) N(2))
PROBE_R(loop_r_n0,      CHAIN W(56) LD0)
PROBE(loop_mru,         LD0 T4 LD0 W(40))
PROBE(loop_mru_n,       LD0 TN LD0 W(40))
PROBE_R(loop_r_mru,     LD0 T4 LD0 W(40))
PROBE_R(loop_r_mru_n,   LD0 TN LD0 W(40))

int main(void)
{
    unsigned i;
    const u64 n = 1ull << ITER_LOG2;
    const u64 set = EA(conflict) + SET_OFF;

    for (i = 0; i < PAYLOAD; i++)
        out[i] = 0;
    for (i = 0; i < 8; i++) {
        volatile u64 *line =
            (volatile u64 *)(unsigned long)(set + 8192u * ((i + 4) % 8));
        line[0] = 0;
        line[1] = set + 8192u * ((i + 5) % 8);
    }
    ((volatile u64 *)(unsigned long)(set + B0_OFF - SET_OFF))[2] =
        set + B0_OFF - SET_OFF;

    TIMED(0, loop_n0(n));
    TIMED(1, loop_n1(n));
    TIMED(2, loop_n2(n));
    TIMED(3, loop_n3(n));
    TIMED(4, loop_n4(n));
    TIMED(5, loop_n5(n));
    TIMED(6, loop_w57(n));
    TIMED(7, loop_n5_w57(n));
    TIMED(8, loop_n5_end(n));
    TIMED(9, loop_after(n));
    TIMED(10, loop_hit0(n));
    TIMED(11, loop_hit1(n));
    TIMED(12, loop_hit3(n));
    TIMED(13, loop_hit0_no(n));
    TIMED(14, loop_none_no(n));
    TIMED(15, loop_off0(n));
    TIMED(16, loop_hit00(n));
    TIMED(17, loop_after3(n));
    TIMED(18, loop_link(n));
    TIMED(19, loop_chase(n));
    TIMED(20, loop_link_a(n));
    TIMED(21, loop_link_n1(n));
    TIMED(22, loop_link_1n(n));
    TIMED(23, loop_link_n2(n));
    TIMED(24, loop_link_2n(n));
    TIMED(25, loop_add(n));
    TIMED(26, loop_link_m(n));
    TIMED(27, loop_l2_link(n));
    TIMED(28, loop_l2_chase(n));
    TIMED(29, loop_l2_n4(n));
    TIMED(30, loop_two(n));
    TIMED(31, loop_r_n5(n));
    TIMED(32, loop_r_after(n));
    TIMED(33, loop_r_hit0(n));
    TIMED(34, loop_r_hit1(n));
    TIMED(35, loop_r_hit3(n));
    TIMED(36, loop_r_hit0_no(n));
    TIMED(37, loop_r_none_no(n));
    TIMED(38, loop_r_n0(n));
    TIMED(39, loop_mru(n));
    TIMED(40, loop_mru_n(n));
    TIMED(41, loop_r_mru(n));
    TIMED(42, loop_r_mru_n(n));

    put(2 * LOOPS, (EA(conflict) | EA(r_buf) | EA(b4_buf)) & 0xFFFFull);
    put(2 * LOOPS + 1, REPS);
    put(2 * LOOPS + 2, ITER_LOG2);
    put(2 * LOOPS + 3, 0x50505648ull);

    cgov_write_frame(out, PAYLOAD);
    return 0;
}
