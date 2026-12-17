/* PPU probe: whether an addi's result reaches the address of a dcbf, a
 * dcbst or a dcbz later than it reaches a dependent addi. Each loop runs
 * a fixed body ITER times between two time-base reads, REPS times, and
 * records the smallest and the largest delta. The loop branch is bdnz.
 *
 *   H       line 60 of a 64 KB aligned buffer.
 *   S       line 61 of the same buffer.
 *
 * Every loop runs with r12 = H and r16 = S. Each body is one addi, one
 * cache operation X, then a chain of 128 dependent `addi 9,9,1`. The
 * chain takes longer than one X, so a pass waits for X's address and
 * not for X's work. Each even loop runs X 0(12), which waits for the
 * addi; the odd loop after it runs X 0(16), which does not.
 *
 *   loop  X
 *   0, 1  dcbf
 *   2, 3  dcbst
 *   4, 5  dcbz
 *
 * Payload: big-endian u64 words. Loop i's smallest delta is word 2i and
 * its largest word 2i + 1.
 *   word
 *  12  the low 16 bits of the buffer's address (0)
 *  13  REPS
 *  14  log2 of ITER
 *  15  0x5050_4156 ("PPAV"): the probe wrote every word
 */

#include <sys/process.h>
#include <sys/tty.h>

#include "cgov_lv2.h"
#include "cgov_ppu.h"
#include "cgov_out.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define LOOPS     6
#define WORDS     (2 * LOOPS + 4)
#define PAYLOAD   (WORDS * 8)
#define REPS      5
#define ITER_LOG2 12

#define LINE      128u
#define BUF_BYTES (64u * 1024u)

static volatile unsigned char out[PAYLOAD] __attribute__((aligned(128)));

static unsigned char buf[BUF_BYTES] __attribute__((aligned(65536)));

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

#define CHAIN ".rept 128\n" "addi 9,9,1\n" ".endr\n"
#define ADDI "addi 12,12,0\n"

#define H_LINE (EA(buf) + 60u * LINE)
#define S_LINE (EA(buf) + 61u * LINE)

#define PROBE(name, body)                                          \
    static u64 __attribute__((noinline)) name(u64 n)               \
    {                                                              \
        register u64 p __asm__("12") = H_LINE;                     \
        register u64 s __asm__("16") = S_LINE;                     \
        u64 t0 = timebase();                                       \
        __asm__ volatile (                                         \
            LOOP_BEGIN body LOOP_END                               \
            : "+r"(p)                                              \
            : [n] "r"(n), "r"(s)                                   \
            : "r9", "ctr", "memory");                              \
        return timebase() - t0;                                    \
    }

PROBE(loop_dcbf,    ADDI "dcbf 0,12\n" CHAIN)
PROBE(loop_dcbf_c,  ADDI "dcbf 0,16\n" CHAIN)
PROBE(loop_dcbst,   ADDI "dcbst 0,12\n" CHAIN)
PROBE(loop_dcbst_c, ADDI "dcbst 0,16\n" CHAIN)
PROBE(loop_dcbz,    ADDI "dcbz 0,12\n" CHAIN)
PROBE(loop_dcbz_c,  ADDI "dcbz 0,16\n" CHAIN)

int main(void)
{
    unsigned i;
    const u64 n = 1ull << ITER_LOG2;

    for (i = 0; i < PAYLOAD; i++)
        out[i] = 0;
    for (i = 0; i < BUF_BYTES / 8; i++)
        ((volatile u64 *)(unsigned long)EA(buf))[i] = 0;

    TIMED(0, loop_dcbf(n));
    TIMED(1, loop_dcbf_c(n));
    TIMED(2, loop_dcbst(n));
    TIMED(3, loop_dcbst_c(n));
    TIMED(4, loop_dcbz(n));
    TIMED(5, loop_dcbz_c(n));

    put(2 * LOOPS, EA(buf) & 0xFFFFull);
    put(2 * LOOPS + 1, REPS);
    put(2 * LOOPS + 2, ITER_LOG2);
    put(2 * LOOPS + 3, 0x50504156ull);

    cgov_write_frame(out, PAYLOAD);
    return 0;
}
