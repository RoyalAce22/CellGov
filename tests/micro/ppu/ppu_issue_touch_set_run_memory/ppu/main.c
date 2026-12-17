/* PPU probe: whether a run of more than 8 touches of memory lines in one
 * L1 set holds the thread about one memory trip per touch past the
 * eighth, against the same count of touches spread over consecutive L1
 * sets. Each pass sends N touches in a row to N lines that neither
 * cache holds, then runs a dependent multiply chain long enough for
 * every touch to return. Each loop runs a fixed body ITER times between
 * two time-base reads, REPS times, and records the smallest and the
 * largest delta. The loop branch is bdnz.
 *
 * The L1 picks a line's set from address bits 7 to 12, and the L2 from
 * bits 7 to 15. A user page is 64 KB or 1 MB, so the effective and the
 * real address agree in those bits. The buffer is 64 KB aligned.
 *
 * The buffer B is 8 MB. Its first 4 MB hold the same-set ring, its last
 * 4 MB the spread ring. Each ring is 32 groups of 128 KB, and each ring
 * keeps its own pass counter k, which carries over from run to run. Pass
 * k takes group g = (k >> 6) & 31 and column c = k & 63 of its ring:
 *
 *   same-set  line j at g * 128 KB + j * 8192 + c * 128: the lines share
 *             bits 7 to 12, so one L1 set, set c.
 *   spread    line j at g * 128 KB + c * 2048 + j * 128: consecutive L1
 *             sets.
 *
 * No two passes of a ring in 2048 touch one line. Between two touches of
 * a line, its L2 set takes at least 31 other lines: one from each later
 * pass of the same body with the line's column (same-set) or with the
 * column 32 apart too (spread), or 240 or more from a run of bodies 1 to
 * 4 or of body 8 between. The L2 is 8-way, so every touch reaches memory.
 *
 * r12 is the chain: r15 holds 1, so a mulld keeps r12.
 *
 *   S      = rlwinm 26,27,11,10,14; rlwinm 25,27,7,19,24;
 *            add 26,26,25; add 26,26,28; addi 27,27,1   (same-set base)
 *   P      = rlwinm 26,27,11,10,14; rlwinm 25,27,11,15,20;
 *            add 26,26,25; add 26,26,28; addi 27,27,1   (spread base)
 *   Q(n)   = n x (dcbt 0,26; addi 26,26,8192)     n lines in one L1 set
 *   T(n)   = n x (dcbt 0,26; addi 26,26,128)      n lines in n L1 sets
 *   W      = 800 x mulld 12,12,15                 (about 11200 cycles)
 *
 *   body   pass
 *   0      S W           (its own counter; it touches nothing)
 *   1      S Q(8) W
 *   2      S Q(9) W
 *   3      S Q(12) W
 *   4      S Q(16) W
 *   5      P T(8) W
 *   6      P T(9) W
 *   7      P T(12) W
 *   8      P T(16) W
 *
 * Bodies 2 to 4 against body 1 time the same-set touches past the
 * eighth, and bodies 6 to 8 against body 5 the spread ones.
 *
 * Loop BODIES * r + b runs body b in round r. Rounds 0 and 2 run bodies
 * 0 to 8 in order, rounds 1 and 3 run them 8 down to 0.
 *
 * Payload: big-endian u64 words. Loop i's smallest delta is word 2i and
 * its largest word 2i + 1.
 *   word
 *  72  the low 16 bits of the buffer's address (0)
 *  73  REPS
 *  74  log2 of ITER
 *  75  ROUNDS
 *  76  0x5054534d ("PTSM"): the probe wrote every word
 */

#include <sys/process.h>
#include <sys/tty.h>

#include "cgov_lv2.h"
#include "cgov_ppu.h"
#include "cgov_out.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define BODIES    9
#define ROUNDS    4
#define LOOPS     (ROUNDS * BODIES)
#define WORDS     (2 * LOOPS + 5)
#define PAYLOAD   (WORDS * 8)
#define REPS      15
#define ITER_LOG2 10

#define RING      (4u * 1024u * 1024u)
#define B_BYTES   (2u * RING)

static volatile unsigned char out[PAYLOAD] __attribute__((aligned(128)));

static unsigned char b_buf[B_BYTES] __attribute__((aligned(65536)));
static u64 k_none, k_same, k_spread;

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

#define S  "rlwinm 26,27,11,10,14\n" "rlwinm 25,27,7,19,24\n" \
           "add 26,26,25\n" "add 26,26,28\n" "addi 27,27,1\n"
#define P  "rlwinm 26,27,11,10,14\n" "rlwinm 25,27,11,15,20\n" \
           "add 26,26,25\n" "add 26,26,28\n" "addi 27,27,1\n"
/* dcbt 0,r26 */
#define DCBT ".long 0x7c00d22c\n"
#define Q(n) ".rept " #n "\n" DCBT "addi 26,26,8192\n" ".endr\n"
#define T(n) ".rept " #n "\n" DCBT "addi 26,26,128\n" ".endr\n"
#define W  ".rept 800\n" "mulld 12,12,15\n" ".endr\n"

#define PROBE(name, body, counter, ring)                           \
    static u64 __attribute__((noinline)) name(u64 n)               \
    {                                                              \
        register u64 p __asm__("12") = 1;                          \
        register u64 one __asm__("15") = 1;                        \
        register u64 k __asm__("27") = counter;                    \
        register u64 base __asm__("28") = EA(b_buf) + (ring);      \
        u64 t0 = timebase();                                       \
        __asm__ volatile (                                         \
            LOOP_BEGIN body LOOP_END                               \
            : "+r"(p), "+r"(k)                                     \
            : [n] "r"(n), "r"(one), "r"(base)                      \
            : "r25", "r26", "ctr", "memory");                      \
        counter = k;                                               \
        return timebase() - t0;                                    \
    }

PROBE(body_0, S W, k_none, 0)
PROBE(body_1, S Q(8) W, k_same, 0)
PROBE(body_2, S Q(9) W, k_same, 0)
PROBE(body_3, S Q(12) W, k_same, 0)
PROBE(body_4, S Q(16) W, k_same, 0)
PROBE(body_5, P T(8) W, k_spread, RING)
PROBE(body_6, P T(9) W, k_spread, RING)
PROBE(body_7, P T(12) W, k_spread, RING)
PROBE(body_8, P T(16) W, k_spread, RING)

/* Body b in round r. */
#define RUN(r, b) TIMED(BODIES * (r) + (b), body_##b(n))

#define FORWARD(r)                                     \
    do {                                               \
        RUN(r, 0); RUN(r, 1); RUN(r, 2); RUN(r, 3);    \
        RUN(r, 4); RUN(r, 5); RUN(r, 6); RUN(r, 7);    \
        RUN(r, 8);                                     \
    } while (0)

#define BACKWARD(r)                                    \
    do {                                               \
        RUN(r, 8); RUN(r, 7); RUN(r, 6); RUN(r, 5);    \
        RUN(r, 4); RUN(r, 3); RUN(r, 2); RUN(r, 1);    \
        RUN(r, 0);                                     \
    } while (0)

int main(void)
{
    unsigned i;
    const u64 n = 1ull << ITER_LOG2;

    for (i = 0; i < PAYLOAD; i++)
        out[i] = 0;

    FORWARD(0);
    BACKWARD(1);
    FORWARD(2);
    BACKWARD(3);

    put(2 * LOOPS, EA(b_buf) & 0xFFFFull);
    put(2 * LOOPS + 1, REPS);
    put(2 * LOOPS + 2, ITER_LOG2);
    put(2 * LOOPS + 3, ROUNDS);
    put(2 * LOOPS + 4, 0x5054534dull);

    cgov_write_frame(out, PAYLOAD);
    return 0;
}
