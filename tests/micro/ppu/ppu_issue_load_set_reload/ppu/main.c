/* PPU probe: whether a load of an L2 line waits less when the last
 * reload into its L1 set came from a demand load of a memory line. In
 * the ppu_issue_touch_miss_wait capture, a load of an L2 line in the set
 * of a memory touch returns with the touch's last beat. This probe
 * replaces the touch with a load. Each pass loads one memory line, then
 * 0 or 128 independent instructions, then a load of an L2 line in the
 * set of the memory line, or in another set, or no second load. Each
 * loop runs a fixed body ITER times between two time-base reads, REPS
 * times, and records the smallest and the largest delta. The loop branch
 * is bdnz.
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
 *           next one misses the L1 and hits the L2.
 *   O       an 8 MB ring of 8 KB steps, 32 KB past the start of the
 *           buffer B. Each pass takes the next step: its memory load
 *           reads line 0 of the step's first 4 KB block, L1 set 0, and
 *           reaches memory. The load misses the ERAT.
 *   R       line 0 of the step four passes back, in L1 set 0, the set
 *           of the memory load. Since its load, set 0 has taken more
 *           lines than its 4 ways, so a load of it misses the L1 and
 *           hits the L2.
 *
 * r12 is the chain: r10 holds A + 640, each line holds zero, and each
 * load is followed by `add 12,10,11`, so r12 stays A + 640 and the next
 * load's address waits for the one before.
 *
 *   P     = ld 11,4096(12); add 12,10,11                    H
 *   S     = add 26,28,27; addi 27,27,8192; rlwinm 27,27,0,9,31
 *   LO    = ld 11,0(26); add 12,10,11                       memory, set 0
 *   LQ    = ldx 11,12,14; add 12,10,11;
 *           addi 14,14,8192; rlwinm 14,14,0,15,31           Q
 *   LR    = ld 11,-32768(26); add 12,10,11                  R
 *   I(n)  = n x addi 9,8,1                                  (independent)
 *   W(k)  = k x mulld 12,12,15                              (r15 = 1)
 *
 *   body
 *   0   P S LO LR W(80)
 *   1   P S LO I(128) LR W(80)
 *   2   P S LO W(80)
 *   3   P S LO LQ W(80)
 *   4   P S LO I(128) LQ W(80)
 *
 * Loop b runs body b in round 0, and loop 5 + b runs it in round 1.
 * Round 0 runs loops 0 to 4 in order, then round 1 runs loops 9 down
 * to 5.
 *
 * The offsets carry over from run to run.
 *
 * Payload: big-endian u64 words. Loop i's smallest delta is word 2i and
 * its largest word 2i + 1.
 *   word
 *  20  the low 16 bits of the two buffers' addresses, ORed (0)
 *  21  REPS
 *  22  log2 of ITER
 *  23  0x50504c57 ("PPLW"): the probe wrote every word
 */

#include <sys/process.h>
#include <sys/tty.h>

#include "cgov_lv2.h"
#include "cgov_ppu.h"
#include "cgov_out.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define BODIES    5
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
#define LO "ld 11,0(26)\n" "add 12,10,11\n"
#define LQ "ldx 11,12,14\n" "add 12,10,11\n" \
           "addi 14,14,8192\n" "rlwinm 14,14,0,15,31\n"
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
        register u64 oo __asm__("27") = o_off;                     \
        register u64 ob __asm__("28") = EA(b_buf) + O_OFF;         \
        u64 t0 = timebase();                                       \
        __asm__ volatile (                                         \
            LOOP_BEGIN body LOOP_END                               \
            : "+r"(p), "+r"(qo), "+r"(oo)                          \
            : [n] "r"(n), "r"(any), "r"(base), "r"(one), "r"(ob)   \
            : "r9", "r11", "r26", "ctr", "memory");                \
        q_off = qo;                                                \
        o_off = oo;                                                \
        return timebase() - t0;                                    \
    }

PROBE(body_0, P S LO LR W(80))
PROBE(body_1, P S LO I(128) LR W(80))
PROBE(body_2, P S LO W(80))
PROBE(body_3, P S LO LQ W(80))
PROBE(body_4, P S LO I(128) LQ W(80))

/* Body b in round r. */
#define RUN(r, b) TIMED(BODIES * (r) + (b), body_##b(n))

int main(void)
{
    unsigned i;
    const u64 n = 1ull << ITER_LOG2;

    for (i = 0; i < PAYLOAD; i++)
        out[i] = 0;

    RUN(0, 0); RUN(0, 1); RUN(0, 2); RUN(0, 3); RUN(0, 4);

    RUN(1, 4); RUN(1, 3); RUN(1, 2); RUN(1, 1); RUN(1, 0);

    put(2 * LOOPS, (EA(a_buf) | EA(b_buf)) & 0xFFFFull);
    put(2 * LOOPS + 1, REPS);
    put(2 * LOOPS + 2, ITER_LOG2);
    put(2 * LOOPS + 3, 0x50504c57ull);

    cgov_write_frame(out, PAYLOAD);
    return 0;
}
