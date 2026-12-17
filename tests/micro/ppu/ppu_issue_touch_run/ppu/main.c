/* PPU probe: whether a long run of touches of memory lines holds the
 * thread once some queue of pending touches is full, and whether a
 * touch past that point is kept or dropped. Each pass sends N touches
 * in a row to N lines that neither cache holds, then runs a dependent
 * multiply chain long enough for every touch to return. Each loop runs
 * a fixed body ITER times between two time-base reads, REPS times, and
 * records the smallest and the largest delta. The loop branch is bdnz.
 *
 * The L1 picks a line's set from address bits 7 to 12. A user page is
 * 64 KB or 1 MB, so the effective and the real address agree in those
 * bits. The buffer is 64 KB aligned.
 *
 *   O   an 8 MB ring of 16 KB steps in the buffer B. Each pass takes
 *       the next step: its touches go to lines 0, 1, ..., N - 1 of the
 *       step, so the first 64 touches go to 64 different L1 sets. Each
 *       touch reaches memory: the ring is 16 times the L2.
 *
 * r12 is the chain: r15 holds 1 and r10 holds 1, so r12 stays 1.
 *
 *   S     = add 26,28,27; addi 27,27,16384; rlwinm 27,27,0,9,31
 *   T(n)  = n x (dcbt 0,26; addi 26,26,128)
 *   W     = 800 x mulld 12,12,15                       (about 11200 cycles)
 *   L     = ld 11,-128(26); add 12,10,11               the last touched line
 *
 *   body       N   load
 *   0          0   -       S W
 *   1          4   -       S T(4) W
 *   2          8   -
 *   3         10   -
 *   4         12   -
 *   5         16   -
 *   6         24   -
 *   7         32   -
 *   8         64   -
 *   9        128   -
 *   10         8   L       S T(8) W L
 *   11        32   L
 *   12       128   L
 *
 * A touch that holds the thread adds its wait to the pass. A touch that
 * the PPE drops leaves its line out of the L1, so L after it reaches
 * memory and adds about 440 cycles; L of a line that arrived hits the
 * L1.
 *
 * Loop b runs body b in round 0, and loop 13 + b runs it in round 1.
 * Round 0 runs loops 0 to 12 in order, then round 1 runs loops 25 down
 * to 13.
 *
 * The ring offset carries over from run to run.
 *
 * Payload: big-endian u64 words. Loop i's smallest delta is word 2i and
 * its largest word 2i + 1.
 *   word
 *  52  the low 16 bits of the buffer's address (0)
 *  53  REPS
 *  54  log2 of ITER
 *  55  0x50505452 ("PPTR"): the probe wrote every word
 */

#include <sys/process.h>
#include <sys/tty.h>

#include "cgov_lv2.h"
#include "cgov_ppu.h"
#include "cgov_out.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define BODIES    13
#define LOOPS     (2 * BODIES)
#define WORDS     (2 * LOOPS + 4)
#define PAYLOAD   (WORDS * 8)
#define REPS      9
#define ITER_LOG2 10

#define B_BYTES   (8u * 1024u * 1024u + 64u * 1024u)

static volatile unsigned char out[PAYLOAD] __attribute__((aligned(128)));

static unsigned char b_buf[B_BYTES] __attribute__((aligned(65536)));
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

#define S  "add 26,28,27\n" "addi 27,27,16384\n" "rlwinm 27,27,0,9,31\n"
/* dcbt 0,r26; addi r26,r26,128 */
#define T(n) ".rept " #n "\n" ".long 0x7c00d22c\n" "addi 26,26,128\n" ".endr\n"
#define W  ".rept 800\n" "mulld 12,12,15\n" ".endr\n"
#define L  "ld 11,-128(26)\n" "add 12,10,11\n"

#define PROBE(name, body)                                          \
    static u64 __attribute__((noinline)) name(u64 n)               \
    {                                                              \
        register u64 base __asm__("10") = 1;                       \
        register u64 p __asm__("12") = 1;                          \
        register u64 one __asm__("15") = 1;                        \
        register u64 oo __asm__("27") = o_off;                     \
        register u64 ob __asm__("28") = EA(b_buf);                 \
        u64 t0 = timebase();                                       \
        __asm__ volatile (                                         \
            LOOP_BEGIN body LOOP_END                               \
            : "+r"(p), "+r"(oo)                                    \
            : [n] "r"(n), "r"(base), "r"(one), "r"(ob)             \
            : "r11", "r26", "ctr", "memory");                      \
        o_off = oo;                                                \
        return timebase() - t0;                                    \
    }

PROBE(body_0,  S W)
PROBE(body_1,  S T(4) W)
PROBE(body_2,  S T(8) W)
PROBE(body_3,  S T(10) W)
PROBE(body_4,  S T(12) W)
PROBE(body_5,  S T(16) W)
PROBE(body_6,  S T(24) W)
PROBE(body_7,  S T(32) W)
PROBE(body_8,  S T(64) W)
PROBE(body_9,  S T(128) W)
PROBE(body_10, S T(8) W L)
PROBE(body_11, S T(32) W L)
PROBE(body_12, S T(128) W L)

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
    RUN(0, 12);

    RUN(1, 12);
    RUN(1, 11); RUN(1, 10); RUN(1, 9); RUN(1, 8);
    RUN(1, 7); RUN(1, 6); RUN(1, 5); RUN(1, 4);
    RUN(1, 3); RUN(1, 2); RUN(1, 1); RUN(1, 0);

    put(2 * LOOPS, EA(b_buf) & 0xFFFFull);
    put(2 * LOOPS + 1, REPS);
    put(2 * LOOPS + 2, ITER_LOG2);
    put(2 * LOOPS + 3, 0x50505452ull);

    cgov_write_frame(out, PAYLOAD);
    return 0;
}
