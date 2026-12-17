/* PPU probe: whether an addi's result reaches the address of a cache
 * operation, a floating-point access or a vector access later than it
 * reaches a dependent addi. Each loop runs a fixed body ITER times
 * between two time-base reads, REPS times, and records the smallest and
 * the largest delta. The loop branch is bdnz.
 *
 *   H       line 60 of a 64 KB aligned buffer.
 *   S       line 61 of the same buffer.
 *
 * Every loop runs with r12 = H and r16 = S. Each even loop is 8 x
 * (addi 12,12,0; X 0(12)), so X waits for the addi. The odd loop after
 * it is 8 x (addi 12,12,0; X 0(16)), so X does not wait.
 *
 *   loop  X
 *   0, 1    dcbt
 *   2, 3    dcbtst
 *   4, 5    dcbf
 *   6, 7    dcbst
 *   8, 9    dcbz
 *   10, 11  lfd 1
 *   12, 13  stfd 1, at 64
 *   14, 15  lwz 11
 *   16, 17  lvx 1
 *   18, 19  stvx 1
 *
 * Payload: big-endian u64 words. Loop i's smallest delta is word 2i and
 * its largest word 2i + 1.
 *   word
 *  40  the low 16 bits of the buffer's address (0)
 *  41  REPS
 *  42  log2 of ITER
 *  43  0x5050_4146 ("PPAF"): the probe wrote every word
 */

#include <sys/process.h>
#include <sys/tty.h>

#include "cgov_lv2.h"
#include "cgov_ppu.h"
#include "cgov_out.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define LOOPS     20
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

#define X8(s) s s s s s s s s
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
            : "r11", "fr1", "v1", "ctr", "memory");                \
        return timebase() - t0;                                    \
    }

PROBE(loop_dcbt,      X8(ADDI "dcbt 0,12\n"))
PROBE(loop_dcbt_c,    X8(ADDI "dcbt 0,16\n"))
PROBE(loop_dcbtst,    X8(ADDI "dcbtst 0,12\n"))
PROBE(loop_dcbtst_c,  X8(ADDI "dcbtst 0,16\n"))
PROBE(loop_dcbf,      X8(ADDI "dcbf 0,12\n"))
PROBE(loop_dcbf_c,    X8(ADDI "dcbf 0,16\n"))
PROBE(loop_dcbst,     X8(ADDI "dcbst 0,12\n"))
PROBE(loop_dcbst_c,   X8(ADDI "dcbst 0,16\n"))
PROBE(loop_dcbz,      X8(ADDI "dcbz 0,12\n"))
PROBE(loop_dcbz_c,    X8(ADDI "dcbz 0,16\n"))
PROBE(loop_lfd,       X8(ADDI "lfd 1,0(12)\n"))
PROBE(loop_lfd_c,     X8(ADDI "lfd 1,0(16)\n"))
PROBE(loop_stfd,      X8(ADDI "stfd 1,64(12)\n"))
PROBE(loop_stfd_c,    X8(ADDI "stfd 1,64(16)\n"))
PROBE(loop_lwz,       X8(ADDI "lwz 11,0(12)\n"))
PROBE(loop_lwz_c,     X8(ADDI "lwz 11,0(16)\n"))
PROBE(loop_lvx,       X8(ADDI "lvx 1,0,12\n"))
PROBE(loop_lvx_c,     X8(ADDI "lvx 1,0,16\n"))
PROBE(loop_stvx,      X8(ADDI "stvx 1,0,12\n"))
PROBE(loop_stvx_c,    X8(ADDI "stvx 1,0,16\n"))

int main(void)
{
    unsigned i;
    const u64 n = 1ull << ITER_LOG2;

    for (i = 0; i < PAYLOAD; i++)
        out[i] = 0;
    for (i = 0; i < BUF_BYTES / 8; i++)
        ((volatile u64 *)(unsigned long)EA(buf))[i] = 0;

    TIMED(0, loop_dcbt(n));
    TIMED(1, loop_dcbt_c(n));
    TIMED(2, loop_dcbtst(n));
    TIMED(3, loop_dcbtst_c(n));
    TIMED(4, loop_dcbf(n));
    TIMED(5, loop_dcbf_c(n));
    TIMED(6, loop_dcbst(n));
    TIMED(7, loop_dcbst_c(n));
    TIMED(8, loop_dcbz(n));
    TIMED(9, loop_dcbz_c(n));
    TIMED(10, loop_lfd(n));
    TIMED(11, loop_lfd_c(n));
    TIMED(12, loop_stfd(n));
    TIMED(13, loop_stfd_c(n));
    TIMED(14, loop_lwz(n));
    TIMED(15, loop_lwz_c(n));
    TIMED(16, loop_lvx(n));
    TIMED(17, loop_lvx_c(n));
    TIMED(18, loop_stvx(n));
    TIMED(19, loop_stvx_c(n));

    put(2 * LOOPS, EA(buf) & 0xFFFFull);
    put(2 * LOOPS + 1, REPS);
    put(2 * LOOPS + 2, ITER_LOG2);
    put(2 * LOOPS + 3, 0x50504146ull);

    cgov_write_frame(out, PAYLOAD);
    return 0;
}
