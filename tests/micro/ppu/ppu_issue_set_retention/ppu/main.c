/* PPU probe: which lines of one L1 set the L1 keeps from one pass to the
 * next. Each loop runs a fixed body ITER times between two time-base
 * reads, REPS times, and records the smallest and the largest delta.
 * The loop branch is bdnz.
 *
 * The L1 picks a line's set from address bits 7 to 12 and the L2 from
 * bits 7 to 15. A user page is 64 KB or 1 MB, so the effective and the
 * real address agree in those bits. The buffer is 64 KB aligned.
 *
 *   Bi   line i (0 to 7) of a 64 KB conflict buffer in L1 set 37: the
 *        buffer's line 37, plus 8 KB times i. Each Bi has an L2 set of
 *        its own, so after the first pass each Bi stays in the L2.
 *   Di   the same in L1 set 10.
 *
 * r10 holds B4 and r16 holds D4. Each line holds zero.
 *
 *   Ci   = ld 11,8192(i-4)(12); add 12,10,11     Bi, on the chain
 *   Ei   = ld 11,8192(i-4)(12); add 12,16,11     Di, on the chain
 *   I4   = ld 9,0(10)                             B4, off the chain
 *   T4   = addi 8,10,0; dcbt 0,8                  a touch of B4
 *   Tk   = addi 8,10,8192(k-4); dcbt 0,8          a touch of Bk
 *   L    = ld 26..29 of B0..B3 off r10, then add 26,26,27 and
 *          add 28,28,29: four loads that do not wait for each other
 *   W(k) = k x mulld 12,12,15                    (r15 = 1)
 *
 * The chain keeps r12 at B4 (or D4), and each load's address waits for
 * the load before it.
 *
 *   loop  body
 *   0     C0 x 8
 *   1     C0 C1 C2 C3 C0 C1 C2 C3
 *   2     C0 C1 C2 C0 C1 C2 C0 C1
 *   3     C0 C1 C2 C3 C4 C0 C0 C0
 *   4     C0 C1 C2 C3 C4 C5 C0 C0
 *   5     C0 C1 C2 C3 C4 C5 C6 C7
 *   6     E0 E1 E2 E3 E0 E1 E2 E3
 *   7     C0 C1 C2 C3 W(56) C0
 *   8     E0 E1 E2 E3 W(56) E0
 *   9     C0 C1 C2 C3 C0 C4 C1 C2 C3
 *   10    C0 C1 C2 C3 C0 C4 C3 C2 C1
 *   11    C0 C1 C2 C3 I4 C0 C1 C2 C3
 *   12    C0 C1 C2 C3 I4 W(8) C0 C1 C2 C3
 *   13    C0 C1 C2 C3 T4 C0 C1 C2 C3
 *   14    C0 C1 C2 C3 T4 W(8) C0 C1 C2 C3
 *   15    T4 W(40) C0 C1 C2 C3
 *   16    C4 W(40) C0 C1 C2 C3
 *   17    C0 C1 C2 C3 nop
 *   18    L T4 C4
 *   19    L C4
 *   20    L nop
 *   21    C0 C1 C2 C3 T4 T5 T6 T7 W(40) C0 C1 C2 C3
 *
 * Loops 0 to 5 cycle 1 to 8 lines through the set. Loops 6 and 8 repeat
 * loops 1 and 7 in another set. Loops 9 and 10 make B1 or B3 the line a
 * true LRU and a tree pseudo-LRU disagree on. Loops 11 to 14 time
 * whether a miss or a touch drops its victim when it is sent or when
 * its line returns. Loops 18 to 20 load four lines of the set together
 * after a pass that brings a fifth.
 *
 * Payload: big-endian u64 words. Loop i's smallest delta is word 2i and
 * its largest word 2i + 1.
 *   word
 *  44  the low 16 bits of the buffer's address (0)
 *  45  REPS
 *  46  log2 of ITER
 *  47  0x50505352 ("PPSR"): the probe wrote every word
 */

#include <sys/process.h>
#include <sys/tty.h>

#include "cgov_lv2.h"
#include "cgov_ppu.h"
#include "cgov_out.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define LOOPS     22
#define WORDS     (2 * LOOPS + 4)
#define PAYLOAD   (WORDS * 8)
#define REPS      5
#define ITER_LOG2 12

#define LINE      128
#define CONFLICT_BYTES (64u * 1024u)
#define B4_OFF    (32u * 1024u + 37u * LINE)
#define D4_OFF    (32u * 1024u + 10u * LINE)

static volatile unsigned char out[PAYLOAD] __attribute__((aligned(128)));

static unsigned char conflict[CONFLICT_BYTES] __attribute__((aligned(65536)));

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

#define C0 "ld 11,-32768(12)\n" "add 12,10,11\n"
#define C1 "ld 11,-24576(12)\n" "add 12,10,11\n"
#define C2 "ld 11,-16384(12)\n" "add 12,10,11\n"
#define C3 "ld 11,-8192(12)\n"  "add 12,10,11\n"
#define C4 "ld 11,0(12)\n"      "add 12,10,11\n"
#define C5 "ld 11,8192(12)\n"   "add 12,10,11\n"
#define C6 "ld 11,16384(12)\n"  "add 12,10,11\n"
#define C7 "ld 11,24576(12)\n"  "add 12,10,11\n"
#define E0 "ld 11,-32768(12)\n" "add 12,16,11\n"
#define E1 "ld 11,-24576(12)\n" "add 12,16,11\n"
#define E2 "ld 11,-16384(12)\n" "add 12,16,11\n"
#define E3 "ld 11,-8192(12)\n"  "add 12,16,11\n"
#define C0123 C0 C1 C2 C3
#define I4 "ld 9,0(10)\n"
/* dcbt 0,r8 */
#define T(off) "addi 8,10," #off "\n" ".long 0x7c00422c\n"
#define T4 T(0)
#define L                                                          \
    "ld 26,-32768(10)\n" "ld 27,-24576(10)\n"                      \
    "ld 28,-16384(10)\n" "ld 29,-8192(10)\n"                       \
    "add 26,26,27\n" "add 28,28,29\n"
#define W(k) ".rept " #k "\n" "mulld 12,12,15\n" ".endr\n"
#define NOP "nop\n"

#define PROBE(name, start, body)                                   \
    static u64 __attribute__((noinline)) name(u64 n)               \
    {                                                              \
        register u64 b4 __asm__("10") = EA(conflict) + B4_OFF;     \
        register u64 p __asm__("12") = EA(conflict) + (start);     \
        register u64 one __asm__("15") = 1;                        \
        register u64 d4 __asm__("16") = EA(conflict) + D4_OFF;     \
        u64 t0 = timebase();                                       \
        __asm__ volatile (                                         \
            LOOP_BEGIN body LOOP_END                               \
            : "+r"(p)                                              \
            : [n] "r"(n), "r"(b4), "r"(one), "r"(d4)               \
            : "r8", "r9", "r11", "r26", "r27", "r28", "r29",       \
              "ctr", "memory");                                    \
        return timebase() - t0;                                    \
    }

PROBE(loop_one,      B4_OFF, C0 C0 C0 C0 C0 C0 C0 C0)
PROBE(loop_four,     B4_OFF, C0123 C0123)
PROBE(loop_three,    B4_OFF, C0 C1 C2 C0 C1 C2 C0 C1)
PROBE(loop_five,     B4_OFF, C0123 C4 C0 C0 C0)
PROBE(loop_six,      B4_OFF, C0123 C4 C5 C0 C0)
PROBE(loop_eight,    B4_OFF, C0123 C4 C5 C6 C7)
PROBE(loop_four_d,   D4_OFF, E0 E1 E2 E3 E0 E1 E2 E3)
PROBE(loop_wait,     B4_OFF, C0123 W(56) C0)
PROBE(loop_wait_d,   D4_OFF, E0 E1 E2 E3 W(56) E0)
PROBE(loop_lru_fwd,  B4_OFF, C0123 C0 C4 C1 C2 C3)
PROBE(loop_lru_back, B4_OFF, C0123 C0 C4 C3 C2 C1)
PROBE(loop_miss,     B4_OFF, C0123 I4 C0123)
PROBE(loop_miss_w,   B4_OFF, C0123 I4 W(8) C0123)
PROBE(loop_touch,    B4_OFF, C0123 T4 C0123)
PROBE(loop_touch_w,  B4_OFF, C0123 T4 W(8) C0123)
PROBE(loop_t_first,  B4_OFF, T4 W(40) C0123)
PROBE(loop_c_first,  B4_OFF, C4 W(40) C0123)
PROBE(loop_alone,    B4_OFF, C0123 NOP)
PROBE(loop_l_touch,  B4_OFF, L T4 C4)
PROBE(loop_l_load,   B4_OFF, L C4)
PROBE(loop_l,        B4_OFF, L NOP)
PROBE(loop_touches,  B4_OFF,
      C0123 T4 T(8192) T(16384) T(24576) W(40) C0123)

int main(void)
{
    unsigned i;
    const u64 n = 1ull << ITER_LOG2;

    for (i = 0; i < PAYLOAD; i++)
        out[i] = 0;

    TIMED(0, loop_one(n));
    TIMED(1, loop_four(n));
    TIMED(2, loop_three(n));
    TIMED(3, loop_five(n));
    TIMED(4, loop_six(n));
    TIMED(5, loop_eight(n));
    TIMED(6, loop_four_d(n));
    TIMED(7, loop_wait(n));
    TIMED(8, loop_wait_d(n));
    TIMED(9, loop_lru_fwd(n));
    TIMED(10, loop_lru_back(n));
    TIMED(11, loop_miss(n));
    TIMED(12, loop_miss_w(n));
    TIMED(13, loop_touch(n));
    TIMED(14, loop_touch_w(n));
    TIMED(15, loop_t_first(n));
    TIMED(16, loop_c_first(n));
    TIMED(17, loop_alone(n));
    TIMED(18, loop_l_touch(n));
    TIMED(19, loop_l_load(n));
    TIMED(20, loop_l(n));
    TIMED(21, loop_touches(n));

    put(2 * LOOPS, EA(conflict) & 0xFFFFull);
    put(2 * LOOPS + 1, REPS);
    put(2 * LOOPS + 2, ITER_LOG2);
    put(2 * LOOPS + 3, 0x50505352ull);

    cgov_write_frame(out, PAYLOAD);
    return 0;
}
