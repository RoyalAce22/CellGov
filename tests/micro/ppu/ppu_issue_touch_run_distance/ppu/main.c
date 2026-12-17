/* PPU probe: how long a load of a line the L1 holds waits after a long
 * run of touches of memory lines, when a dependent multiply chain or a
 * run of no-ops of each of several lengths comes between the run and the
 * load. Each pass sends touches to lines that neither cache holds, then
 * runs a dependent multiply chain long enough for every touch to return.
 * Each loop runs a fixed body ITER times between two time-base reads,
 * REPS times, and records the smallest and the largest delta. The loop
 * branch is bdnz.
 *
 * The L1 picks a line's set from address bits 7 to 12. A user page is
 * 64 KB or 1 MB, so the effective and the real address agree in those
 * bits. The buffer is 64 KB aligned.
 *
 *   O   an 8 MB ring of 16 KB steps in the buffer B. Each pass takes
 *       the next step: its touches go to lines 0, 1, ..., N - 1 of the
 *       step. Each touch reaches memory: the ring is 16 times the L2.
 *   H   one line that each pass with a load loads, so the L1 holds it.
 *
 * r12 is the chain: r15 holds 1, so a mulld keeps r12. The load feeds
 * r12 through an add, so the next instruction waits for the load.
 *
 *   S      = add 26,28,27; addi 27,27,16384; rlwinm 27,27,0,9,31
 *   T(n)   = n x (dcbt 0,26; addi 26,26,128)
 *   M(n)   = n x mulld 12,12,15                   (about 14 cycles each)
 *   W      = M(800)                               (about 11200 cycles)
 *   N(n)   = n x ori 0,0,0
 *   H1     = ld 11,0(29); add 12,10,11            the L1 line H
 *
 *   body   pass
 *   0      S W
 *   1      S T(32) W
 *   2      S T(128) W
 *   3      S T(128) H1 W
 *   4      S T(128) M(25) H1 M(775)
 *   5      S T(128) M(50) H1 M(750)
 *   6      S T(128) M(100) H1 M(700)
 *   7      S T(128) M(200) H1 M(600)
 *   8      S T(128) M(400) H1 M(400)
 *   9      S T(128) W H1
 *   10     S T(32) H1 W
 *   11     S T(32) M(50) H1 M(750)
 *   12     S T(32) M(200) H1 M(600)
 *   13     S T(32) W H1
 *   14     S N(2000) W
 *   15     S T(128) N(2000) H1 W
 *
 * Bodies 3 to 9 against body 2, and 10 to 13 against body 1, time the
 * load's wait at each chain length between the run and the load. Body
 * 15 against bodies 3 and 14 times the wait after no-ops in place of
 * the chain.
 *
 * Loop b runs body b in round 0, and loop 16 + b runs it in round 1.
 * Round 0 runs loops 0 to 15 in order, then round 1 runs loops 31 down
 * to 16.
 *
 * The ring offset carries over from run to run.
 *
 * Payload: big-endian u64 words. Loop i's smallest delta is word 2i and
 * its largest word 2i + 1.
 *   word
 *  64  the low 16 bits of the buffer's address (0)
 *  65  REPS
 *  66  log2 of ITER
 *  67  0x50545244 ("PTRD"): the probe wrote every word
 */

#include <sys/process.h>
#include <sys/tty.h>

#include "cgov_lv2.h"
#include "cgov_ppu.h"
#include "cgov_out.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define BODIES    16
#define LOOPS     (2 * BODIES)
#define WORDS     (2 * LOOPS + 4)
#define PAYLOAD   (WORDS * 8)
#define REPS      9
#define ITER_LOG2 10

#define B_BYTES   (8u * 1024u * 1024u + 64u * 1024u)

static volatile unsigned char out[PAYLOAD] __attribute__((aligned(128)));

static unsigned char b_buf[B_BYTES] __attribute__((aligned(65536)));
static unsigned char h_buf[128] __attribute__((aligned(128)));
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
/* dcbt 0,r26 */
#define DCBT ".long 0x7c00d22c\n"
#define T(n) ".rept " #n "\n" DCBT "addi 26,26,128\n" ".endr\n"
#define M(n) ".rept " #n "\n" "mulld 12,12,15\n" ".endr\n"
#define W  M(800)
#define N(n) ".rept " #n "\n" "ori 0,0,0\n" ".endr\n"
#define H1 "ld 11,0(29)\n" "add 12,10,11\n"

#define PROBE(name, body)                                          \
    static u64 __attribute__((noinline)) name(u64 n)               \
    {                                                              \
        register u64 base __asm__("10") = 1;                       \
        register u64 p __asm__("12") = 1;                          \
        register u64 one __asm__("15") = 1;                        \
        register u64 oo __asm__("27") = o_off;                     \
        register u64 ob __asm__("28") = EA(b_buf);                 \
        register u64 oh __asm__("29") = EA(h_buf);                 \
        u64 t0 = timebase();                                       \
        __asm__ volatile (                                         \
            LOOP_BEGIN body LOOP_END                               \
            : "+r"(p), "+r"(oo)                                    \
            : [n] "r"(n), "r"(base), "r"(one), "r"(ob), "r"(oh)    \
            : "r11", "r26", "ctr", "memory");                      \
        o_off = oo;                                                \
        return timebase() - t0;                                    \
    }

PROBE(body_0,  S W)
PROBE(body_1,  S T(32) W)
PROBE(body_2,  S T(128) W)
PROBE(body_3,  S T(128) H1 W)
PROBE(body_4,  S T(128) M(25) H1 M(775))
PROBE(body_5,  S T(128) M(50) H1 M(750))
PROBE(body_6,  S T(128) M(100) H1 M(700))
PROBE(body_7,  S T(128) M(200) H1 M(600))
PROBE(body_8,  S T(128) M(400) H1 M(400))
PROBE(body_9,  S T(128) W H1)
PROBE(body_10, S T(32) H1 W)
PROBE(body_11, S T(32) M(50) H1 M(750))
PROBE(body_12, S T(32) M(200) H1 M(600))
PROBE(body_13, S T(32) W H1)
PROBE(body_14, S N(2000) W)
PROBE(body_15, S T(128) N(2000) H1 W)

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

    RUN(1, 15); RUN(1, 14); RUN(1, 13); RUN(1, 12);
    RUN(1, 11); RUN(1, 10); RUN(1, 9); RUN(1, 8);
    RUN(1, 7); RUN(1, 6); RUN(1, 5); RUN(1, 4);
    RUN(1, 3); RUN(1, 2); RUN(1, 1); RUN(1, 0);

    put(2 * LOOPS, EA(b_buf) & 0xFFFFull);
    put(2 * LOOPS + 1, REPS);
    put(2 * LOOPS + 2, ITER_LOG2);
    put(2 * LOOPS + 3, 0x50545244ull);

    cgov_write_frame(out, PAYLOAD);
    return 0;
}
