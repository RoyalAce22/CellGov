/* PPU probe: what a load from memory costs after a touch of another line
 * of its 4 KB block, against the same load with no touch, after a dcbz
 * of that line, and after a touch of its block in the pass before; and
 * what one touch adds to a pass with no load or with a load of an L2
 * line. Each loop runs a fixed body ITER times between two time-base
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
 *           odd 4 KB blocks of A, so every load of them hits the ERAT.
 *   O       an 8 MB ring of 8 KB steps, 32 KB past the start of the
 *           buffer B. Each pass takes the next step, whose first 4 KB
 *           block no access used for 1024 passes, so the ERAT does not
 *           hold the block and no cache holds its lines.
 *   M       line 17 of the step's first block, in L1 set 17. A load of
 *           it reaches memory.
 *   X       line 17 of the step before. No access used the line, so a
 *           load of it reaches memory. The pass before touched line 0
 *           of its block, so the ERAT holds the block.
 *
 * r12 is the chain: r10 holds A + 640, each line holds zero, and each
 * load is followed by `add 12,10,11`, so r12 stays A + 640 and the next
 * load's address waits for the one before.
 *
 *   P     = ld 11,4096(12); add 12,10,11                    H
 *   S     = add 26,28,27; addi 27,27,8192; rlwinm 27,27,0,9,31
 *   N     = S; 8 x nop
 *   T     = S; dcbt 26,16; 7 x nop          line 0 of the step's block
 *   Z     = S; dcbz 26,16; 7 x nop          line 0 of the step's block
 *   LQ    = ldx 11,12,14; add 12,10,11;
 *           addi 14,14,8192; rlwinm 14,14,0,15,31           Q
 *   LM    = ld 11,2176(26); add 12,10,11                    M
 *   LX    = ld 11,-6016(26); add 12,10,11                   X
 *   W(k)  = k x mulld 12,12,15                              (r15 = 1)
 *   (r16 holds 0)
 *
 *   body
 *   0   P N W(80)
 *   1   P T W(80)
 *   2   P N LM W(80)
 *   3   P T LM W(80)
 *   4   P Z LM W(80)
 *   5   P Z W(80)
 *   6   P N LQ W(80)
 *   7   P T LQ W(80)
 *   8   P T LX W(80)
 *
 * Body 2's load misses the ERAT. In bodies 3 and 4 the touch or the
 * dcbz before the load puts the block in the ERAT, and only the touch
 * reads a line of the block from memory. Body 8's load hits the ERAT,
 * and the last read of its block from memory was a pass before.
 *
 * Each body runs in four rounds. Rounds 0 and 1 run it ITER_LONG times
 * a run, and rounds 2 and 3 ITER_SHORT times, a quarter of the time a
 * run is open to whatever else the console does. Loop 9r + b runs body
 * b in round r. Rounds 0 and 2 run their loops in order, and rounds 1
 * and 3 in the opposite order, after them.
 *
 * The offsets carry over from run to run.
 *
 * Payload: big-endian u64 words. Loop i's smallest delta is word 2i and
 * its largest word 2i + 1.
 *   word
 *  72  the low 16 bits of the two buffers' addresses, ORed (0)
 *  73  REPS
 *  74  log2 of ITER_LONG
 *  75  log2 of ITER_SHORT
 *  76  0x5050424c ("PPBL"): the probe wrote every word
 */

#include <sys/process.h>
#include <sys/tty.h>

#include "cgov_lv2.h"
#include "cgov_ppu.h"
#include "cgov_out.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define BODIES    9
#define LOOPS     (4 * BODIES)
#define WORDS     (2 * LOOPS + 5)
#define PAYLOAD   (WORDS * 8)
#define REPS      15
#define ITER_LONG_LOG2  12
#define ITER_SHORT_LOG2 10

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
#define N  S ".rept 8\n" "nop\n" ".endr\n"
/* dcbt r26,r16 */
#define T  S ".long 0x7c1a822c\n" ".rept 7\n" "nop\n" ".endr\n"
/* dcbz r26,r16 */
#define Z  S ".long 0x7c1a87ec\n" ".rept 7\n" "nop\n" ".endr\n"
#define LQ "ldx 11,12,14\n" "add 12,10,11\n" \
           "addi 14,14,8192\n" "rlwinm 14,14,0,15,31\n"
#define LM "ld 11,2176(26)\n" "add 12,10,11\n"
#define LX "ld 11,-6016(26)\n" "add 12,10,11\n"
#define W(k) ".rept " #k "\n" "mulld 12,12,15\n" ".endr\n"

#define PROBE(name, body)                                          \
    static u64 __attribute__((noinline)) name(u64 n)               \
    {                                                              \
        register u64 base __asm__("10") = EA(a_buf) + 640;         \
        register u64 p __asm__("12") = EA(a_buf) + 640;            \
        register u64 qo __asm__("14") = q_off;                     \
        register u64 one __asm__("15") = 1;                        \
        register u64 k0 __asm__("16") = 0;                         \
        register u64 oo __asm__("27") = o_off;                     \
        register u64 ob __asm__("28") = EA(b_buf) + O_OFF;         \
        u64 t0 = timebase();                                       \
        __asm__ volatile (                                         \
            LOOP_BEGIN body LOOP_END                               \
            : "+r"(p), "+r"(qo), "+r"(oo)                          \
            : [n] "r"(n), "r"(base), "r"(one), "r"(k0), "r"(ob)    \
            : "r11", "r26", "ctr", "memory");                      \
        q_off = qo;                                                \
        o_off = oo;                                                \
        return timebase() - t0;                                    \
    }

PROBE(body_0, P N W(80))
PROBE(body_1, P T W(80))
PROBE(body_2, P N LM W(80))
PROBE(body_3, P T LM W(80))
PROBE(body_4, P Z LM W(80))
PROBE(body_5, P Z W(80))
PROBE(body_6, P N LQ W(80))
PROBE(body_7, P T LQ W(80))
PROBE(body_8, P T LX W(80))

/* Body b in round r, n times a run. */
#define RUN(r, b) TIMED(BODIES * (r) + (b), body_##b(n))

/* Every body in round r in order, then in round r + 1 in the opposite
 * order. */
#define ROUNDS(r)                                                  \
    do {                                                           \
        RUN(r, 0); RUN(r, 1); RUN(r, 2); RUN(r, 3); RUN(r, 4);     \
        RUN(r, 5); RUN(r, 6); RUN(r, 7); RUN(r, 8);                \
        RUN(r + 1, 8); RUN(r + 1, 7); RUN(r + 1, 6);               \
        RUN(r + 1, 5); RUN(r + 1, 4); RUN(r + 1, 3);               \
        RUN(r + 1, 2); RUN(r + 1, 1); RUN(r + 1, 0);               \
    } while (0)

int main(void)
{
    unsigned i;
    u64 n;

    for (i = 0; i < PAYLOAD; i++)
        out[i] = 0;

    n = 1ull << ITER_LONG_LOG2;
    ROUNDS(0);
    n = 1ull << ITER_SHORT_LOG2;
    ROUNDS(2);

    put(2 * LOOPS, (EA(a_buf) | EA(b_buf)) & 0xFFFFull);
    put(2 * LOOPS + 1, REPS);
    put(2 * LOOPS + 2, ITER_LONG_LOG2);
    put(2 * LOOPS + 3, ITER_SHORT_LOG2);
    put(2 * LOOPS + 4, 0x5050424cull);

    cgov_write_frame(out, PAYLOAD);
    return 0;
}
