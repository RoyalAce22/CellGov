/* PPU probe: whether a dcbf or a load of a line that a touch still
 * brings frees that touch's entry of the touch queue. Each pass sends 8
 * touches to lines that neither cache holds, which fills the queue, then
 * a dcbf or a load, then a ninth touch or none, then runs a dependent
 * multiply chain long enough for every line to return. A ninth touch
 * that finds the queue full holds the thread until an entry is free.
 * Each loop runs a fixed body ITER times between two time-base reads,
 * REPS times, and records the smallest and the largest delta. The loop
 * branch is bdnz.
 *
 * The L1 picks a line's set from address bits 7 to 12. A user page is
 * 64 KB or 1 MB, so the effective and the real address agree in those
 * bits. The buffer is 64 KB aligned.
 *
 *   O   an 8 MB ring of 16 KB steps in the buffer B. Each pass takes
 *       the next step: its touches go to lines 0, 1, ... of the step.
 *       Each touch reaches memory: the ring is 16 times the L2.
 *
 * r12 is the chain: r15 holds 1, so a mulld keeps r12. No body uses
 * the loaded r11.
 *
 *   S      = add 26,28,27; addi 27,27,16384; rlwinm 27,27,0,9,31
 *   T(n)   = n x (dcbt 0,26; addi 26,26,128)
 *   W      = 800 x mulld 12,12,15                 (about 11200 cycles)
 *   A      = addi 25,26,-1024                     r25: the first touched line
 *   F      = A; dcbf 0,25
 *   L      = A; ld 11,0(25)
 *   X      = addi 25,26,4096                      r25: line 40 of the step,
 *                                                 which no touch brings
 *   G      = X; dcbf 0,25
 *   U      = X; ld 11,0(25)
 *
 *   body   pass
 *   0      S T(8) A W
 *   1      S T(8) A T(1) W
 *   2      S T(8) F W
 *   3      S T(8) F T(1) W
 *   4      S T(8) L W
 *   5      S T(8) L T(1) W
 *   6      S T(8) G W
 *   7      S T(8) G T(1) W
 *   8      S T(8) U W
 *   9      S T(8) U T(1) W
 *
 * Body 1 against body 0 times the ninth touch's hold on a full queue.
 * Body 3 against body 2 times it after a dcbf of the first touched line,
 * and body 5 against body 4 after a load of that line. Bodies 6 to 9
 * time the same with a dcbf or a load of a line no touch brings.
 *
 * Loop b runs body b in round 0, and loop 10 + b runs it in round 1.
 * Round 0 runs loops 0 to 9 in order, then round 1 runs loops 19 down
 * to 10.
 *
 * The ring offset carries over from run to run.
 *
 * Payload: big-endian u64 words. Loop i's smallest delta is word 2i and
 * its largest word 2i + 1.
 *   word
 *  40  the low 16 bits of the buffer's address (0)
 *  41  REPS
 *  42  log2 of ITER
 *  43  0x50544B45 ("PTKE"): the probe wrote every word
 */

#include <sys/process.h>
#include <sys/tty.h>

#include "cgov_lv2.h"
#include "cgov_ppu.h"
#include "cgov_out.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define BODIES    10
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
/* dcbt 0,r26 */
#define DCBT ".long 0x7c00d22c\n"
#define T(n) ".rept " #n "\n" DCBT "addi 26,26,128\n" ".endr\n"
#define W  ".rept 800\n" "mulld 12,12,15\n" ".endr\n"
#define A  "addi 25,26,-1024\n"
#define F  A "dcbf 0,25\n"
#define L  A "ld 11,0(25)\n"
#define X  "addi 25,26,4096\n"
#define G  X "dcbf 0,25\n"
#define U  X "ld 11,0(25)\n"

#define PROBE(name, body)                                          \
    static u64 __attribute__((noinline)) name(u64 n)               \
    {                                                              \
        register u64 p __asm__("12") = 1;                          \
        register u64 one __asm__("15") = 1;                        \
        register u64 oo __asm__("27") = o_off;                     \
        register u64 ob __asm__("28") = EA(b_buf);                 \
        u64 t0 = timebase();                                       \
        __asm__ volatile (                                         \
            LOOP_BEGIN body LOOP_END                               \
            : "+r"(p), "+r"(oo)                                    \
            : [n] "r"(n), "r"(one), "r"(ob)                        \
            : "r11", "r25", "r26", "ctr", "memory");               \
        o_off = oo;                                                \
        return timebase() - t0;                                    \
    }

PROBE(body_0, S T(8) A W)
PROBE(body_1, S T(8) A T(1) W)
PROBE(body_2, S T(8) F W)
PROBE(body_3, S T(8) F T(1) W)
PROBE(body_4, S T(8) L W)
PROBE(body_5, S T(8) L T(1) W)
PROBE(body_6, S T(8) G W)
PROBE(body_7, S T(8) G T(1) W)
PROBE(body_8, S T(8) U W)
PROBE(body_9, S T(8) U T(1) W)

/* Body b in round r. */
#define RUN(r, b) TIMED(BODIES * (r) + (b), body_##b(n))

int main(void)
{
    unsigned i;
    const u64 n = 1ull << ITER_LOG2;

    for (i = 0; i < PAYLOAD; i++)
        out[i] = 0;

    RUN(0, 0); RUN(0, 1); RUN(0, 2); RUN(0, 3); RUN(0, 4);
    RUN(0, 5); RUN(0, 6); RUN(0, 7); RUN(0, 8); RUN(0, 9);

    RUN(1, 9); RUN(1, 8); RUN(1, 7); RUN(1, 6); RUN(1, 5);
    RUN(1, 4); RUN(1, 3); RUN(1, 2); RUN(1, 1); RUN(1, 0);

    put(2 * LOOPS, EA(b_buf) & 0xFFFFull);
    put(2 * LOOPS + 1, REPS);
    put(2 * LOOPS + 2, ITER_LOG2);
    put(2 * LOOPS + 3, 0x50544B45ull);

    cgov_write_frame(out, PAYLOAD);
    return 0;
}
