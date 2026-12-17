/* PPU probe: which line of an L1 set a touch reload from memory replaces
 * when a load hits a line of the set before the reload returns, and
 * what that hit waits. Each loop runs a fixed body ITER times between
 * two time-base reads, REPS times, and records the smallest and the
 * largest delta. The loop branch is bdnz.
 *
 * The L1 picks a line's set from address bits 7 to 12 and the L2 from
 * bits 7 to 15. A user page is 64 KB or 1 MB, so the effective and the
 * real address agree in those bits. Every buffer is 64 KB aligned.
 *
 *   B0..B3  four lines of a 64 KB buffer in L1 set 37: the buffer's
 *           line 37 plus 8 KB times i, in L2 sets 37, 101, 165, 229.
 *   E0..E3  the same lines of a second 64 KB buffer.
 *   B4'     a line of an 8 MB buffer in L1 set 37 and L2 set 293,
 *           64 KB apart from run to run. No other line here uses that
 *           L2 set. Each touch of it reaches memory.
 *
 * r10 = r12 = B0 and r17 = r16 = E0. Each line holds zero.
 *
 *   LDk   = ld 11,8192k(12); add 12,10,11         Bk, on the B chain
 *   EDk   = ld 11,8192k(16); add 16,17,11         Ek, on the E chain
 *   T4    = dcbt r24,r25; addis 25,25,1; rlwinm 25,25,0,9,31   B4'
 *   TN    = T4 with nop for the dcbt
 *   I0    = ld 9,0(10)                            B0, off the chain
 *   W(k)  = k x mulld 12,12,15                    (r15 = 1)
 *   N(k)  = k x nop
 *
 * Each pass loads B0..B3, then E0..E3 at its end. The E lines replace
 * the B lines, so each pass starts with E0..E3 in the set, E3 the most
 * recent, and each B load of the chain misses the L1 and hits the L2.
 * The pass then touches B4' or not, hits a B line or not, waits past
 * the touch reload's return, and loads Bj. Bj's load hits the L1 when
 * the reload replaced another line, and misses it when the reload
 * replaced Bj.
 *
 *   loop 4h + j, j = 0 to 3:
 *     LD0 LD1 LD2 LD3 <h> W(56) LDj W(8) ED0 ED1 ED2 ED3
 *
 *   h  <h>
 *   0  TN N(2)       no touch
 *   1  T4 N(2)       a touch, no hit
 *   2  T4 LD0        a touch, then a hit on B0
 *   3  T4 LD1        a touch, then a hit on B1
 *   4  T4 LD3        a touch, then a hit on B3
 *   5  T4 I0 N(1)    a touch, then a hit on B0 off the chain
 *
 * The buffers' offsets carry over from run to run.
 *
 * Payload: big-endian u64 words. Loop i's smallest delta is word 2i and
 * its largest word 2i + 1.
 *   word
 *  48  the low 16 bits of the three buffers' addresses, ORed (0)
 *  49  REPS
 *  50  log2 of ITER
 *  51  0x50505643 ("PPVC"): the probe wrote every word
 */

#include <sys/process.h>
#include <sys/tty.h>

#include "cgov_lv2.h"
#include "cgov_ppu.h"
#include "cgov_out.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define LOOPS     24
#define WORDS     (2 * LOOPS + 4)
#define PAYLOAD   (WORDS * 8)
#define REPS      9
#define ITER_LOG2 12

#define LINE      128
#define SET_OFF   (37u * LINE)
#define B4_OFF    (32u * 1024u + SET_OFF)
#define BUF_BYTES (64u * 1024u)
#define B4_BYTES  (8u * 1024u * 1024u + 64u * 1024u)

static volatile unsigned char out[PAYLOAD] __attribute__((aligned(128)));

static unsigned char b_buf[BUF_BYTES] __attribute__((aligned(65536)));
static unsigned char e_buf[BUF_BYTES] __attribute__((aligned(65536)));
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
#define ED0 "ld 11,0(16)\n"     "add 16,17,11\n"
#define ED1 "ld 11,8192(16)\n"  "add 16,17,11\n"
#define ED2 "ld 11,16384(16)\n" "add 16,17,11\n"
#define ED3 "ld 11,24576(16)\n" "add 16,17,11\n"
/* dcbt r24,r25 */
#define T4 ".long 0x7c18ca2c\n" "addis 25,25,1\n" "rlwinm 25,25,0,9,31\n"
#define TN "nop\n" "addis 25,25,1\n" "rlwinm 25,25,0,9,31\n"
#define I0 "ld 9,0(10)\n"
#define W(k) ".rept " #k "\n" "mulld 12,12,15\n" ".endr\n"
#define N(k) ".rept " #k "\n" "nop\n" ".endr\n"

#define H0 TN N(2)
#define H1 T4 N(2)
#define H2 T4 LD0
#define H3 T4 LD1
#define H4 T4 LD3
#define H5 T4 I0 N(1)

#define BODY(h, ldj) LD0 LD1 LD2 LD3 h W(56) ldj W(8) ED0 ED1 ED2 ED3

#define PROBE(name, body)                                          \
    static u64 __attribute__((noinline)) name(u64 n)               \
    {                                                              \
        register u64 b0 __asm__("10") = EA(b_buf) + SET_OFF;       \
        register u64 p __asm__("12") = EA(b_buf) + SET_OFF;        \
        register u64 one __asm__("15") = 1;                        \
        register u64 e __asm__("16") = EA(e_buf) + SET_OFF;        \
        register u64 e0 __asm__("17") = EA(e_buf) + SET_OFF;       \
        register u64 b4 __asm__("24") = EA(b4_buf) + B4_OFF;       \
        register u64 b4o __asm__("25") = b4_off;                   \
        u64 t0 = timebase();                                       \
        __asm__ volatile (                                         \
            LOOP_BEGIN body LOOP_END                               \
            : "+r"(p), "+r"(e), "+r"(b4o)                          \
            : [n] "r"(n), "r"(b0), "r"(one), "r"(e0), "r"(b4)      \
            : "r9", "r11", "ctr", "memory");                       \
        b4_off = b4o;                                              \
        return timebase() - t0;                                    \
    }

#define PROBES(h)                                  \
    PROBE(loop_##h##_0, BODY(H##h, LD0))           \
    PROBE(loop_##h##_1, BODY(H##h, LD1))           \
    PROBE(loop_##h##_2, BODY(H##h, LD2))           \
    PROBE(loop_##h##_3, BODY(H##h, LD3))

PROBES(0)
PROBES(1)
PROBES(2)
PROBES(3)
PROBES(4)
PROBES(5)

#define RUN(h)                                     \
    do {                                           \
        TIMED(4 * (h) + 0, loop_##h##_0(n));       \
        TIMED(4 * (h) + 1, loop_##h##_1(n));       \
        TIMED(4 * (h) + 2, loop_##h##_2(n));       \
        TIMED(4 * (h) + 3, loop_##h##_3(n));       \
    } while (0)

int main(void)
{
    unsigned i;
    const u64 n = 1ull << ITER_LOG2;

    for (i = 0; i < PAYLOAD; i++)
        out[i] = 0;

    RUN(0);
    RUN(1);
    RUN(2);
    RUN(3);
    RUN(4);
    RUN(5);

    put(2 * LOOPS, (EA(b_buf) | EA(e_buf) | EA(b4_buf)) & 0xFFFFull);
    put(2 * LOOPS + 1, REPS);
    put(2 * LOOPS + 2, ITER_LOG2);
    put(2 * LOOPS + 3, 0x50505643ull);

    cgov_write_frame(out, PAYLOAD);
    return 0;
}
