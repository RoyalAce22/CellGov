/* PPU probe: where a GPR result reaches the address of a load or a
 * store on L1 hits, and what a chain of loads that miss the L1 and hit
 * the L2 costs a link. Each loop runs a fixed body ITER times between
 * two time-base reads, REPS times, and records the smallest and the
 * largest delta. The loop branch is bdnz.
 *
 * The L1 picks a line's set from address bits 7 to 12 and the L2 from
 * bits 7 to 15. A user page is 64 KB or 1 MB, so the effective and the
 * real address agree in those bits. The buffer is 64 KB aligned, so
 * every line below has an L2 set of its own.
 *
 *   H       the buffer's line 60. Word 0 holds zero.
 *   S       the buffer's line 61. Word 0 holds zero.
 *   Sk      the buffer's line 37 plus 8 KB times k, k = 0 to 7: eight
 *           lines of L1 set 37.
 *   Dk      the buffer's line 40 + (k mod 8) plus 8 KB times (k / 8),
 *           k = 0 to 63: eight lines in each of L1 sets 40 to 47.
 *   Tk      the buffer's line 50 + (k mod 2) plus 8 KB times (k / 2),
 *           k = 0 to 15: eight lines in each of L1 sets 50 and 51.
 *
 * Word 0 of each Sk, Dk and Tk holds zero, and word 1 holds the address
 * of the next line of its ring: S0 to S7, D0 to D63 or T0 to T15, then
 * the first again. A pass of eight loads of a ring misses the L1 at
 * each load, since each L1 set holds 4 lines.
 *
 * Group A runs with r10 = r12 = H and r16 = S, all L1 hits. Group B
 * runs with r12 the first line of the loop's ring. r14 = 0.
 *
 *   P     = ld 12,8(12)                       the next line, as address
 *   PA    = ld 11,8(12); add 12,11,14         the next line, through add
 *   N(k)  = k x nop
 *
 *   loop
 *   group A
 *   0   8 x (addi 12,12,0; ld 11,0(12))
 *   1   8 x (addi 12,12,0; ld 11,0(16))       the load does not wait
 *   2   8 x (addi 12,12,0; std 14,64(12))
 *   3   8 x (addi 12,12,0; std 14,64(16))     the store does not wait
 *   4   8 x (ldu 11,0(12))
 *   5   8 x (stdu 14,0(12))
 *   6   8 x (ld 11,0(12); stdx 14,16,11)
 *   7   8 x (ld 11,0(12); ldx 9,16,11)
 *   8   8 x (ld 11,0(12); add 12,10,11)
 *   9   8 x (addi 12,12,0)
 *   group B
 *   10  8 x PA                                S ring
 *   11  8 x P                                 S ring
 *   12  8 x (ld 11,8(12); N(1); add 12,11,14)  S ring
 *   13  8 x (ld 11,8(12); N(2); add 12,11,14)  S ring
 *   14  8 x (ld 11,8(12); N(4); add 12,11,14)  S ring
 *   15  8 x (ld 11,8(12); N(8); add 12,11,14)  S ring
 *   16  8 x (ld 11,8(12); N(16); add 12,11,14) S ring
 *   17  8 x (P N(4))                          S ring
 *   18  8 x (P N(16))                         S ring
 *   19  8 x P                                 D ring
 *   20  8 x PA                                D ring
 *   21  8 x (ld 11,8(12); N(4); add 12,11,14)  D ring
 *   22  8 x (ld 11,8(12); N(16); add 12,11,14) D ring
 *   23  8 x P                                 T ring
 *   24  8 x PA                                T ring
 *   25  8 x (P N(4))                          D ring
 *
 * Loop 0 against loops 1 and 9 times an addi to a load's address, and
 * loop 2 against loops 3 and 9 an addi to a store's address. Loops 4
 * and 5 time an update to the next access's address, and loops 6 and 7
 * a load to a store's and to a load's index. Loops 10 to 25 time a
 * chain of L2 hits by the sets it uses and by where the add that forms
 * the next address sits.
 *
 * Payload: big-endian u64 words. Loop i's smallest delta is word 2i and
 * its largest word 2i + 1.
 *   word
 *  52  the low 16 bits of the buffer's address (0)
 *  53  REPS
 *  54  log2 of ITER
 *  55  0x5050_4D43 ("PPMC"): the probe wrote every word
 */

#include <sys/process.h>
#include <sys/tty.h>

#include "cgov_lv2.h"
#include "cgov_ppu.h"
#include "cgov_out.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define LOOPS     26
#define WORDS     (2 * LOOPS + 4)
#define PAYLOAD   (WORDS * 8)
#define REPS      5
#define ITER_LOG2 12

#define LINE      128u
#define WAY       8192u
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

#define N(k) ".rept " #k "\n" "nop\n" ".endr\n"
#define X8(s) s s s s s s s s
#define P "ld 12,8(12)\n"
#define PA "ld 11,8(12)\n" "add 12,11,14\n"
/* PA with k nops between the load and the add */
#define PAN(k) "ld 11,8(12)\n" N(k) "add 12,11,14\n"

/* The address of line `set` of the buffer, `way` 8 KB steps on. */
#define LINE_AT(set, way) (EA(buf) + (u64)(set) * LINE + (u64)(way) * WAY)

#define H_LINE LINE_AT(60, 0)
#define S_LINE LINE_AT(61, 0)

#define PROBE_AT(name, start, body)                                \
    static u64 __attribute__((noinline)) name(u64 n)               \
    {                                                              \
        register u64 h __asm__("10") = (start);                    \
        register u64 p __asm__("12") = (start);                    \
        register u64 s __asm__("16") = S_LINE;                     \
        register u64 zero __asm__("14") = 0;                       \
        u64 t0 = timebase();                                       \
        __asm__ volatile (                                         \
            LOOP_BEGIN body LOOP_END                               \
            : "+r"(p)                                              \
            : [n] "r"(n), "r"(h), "r"(s), "r"(zero)                \
            : "r9", "r11", "ctr", "memory");                       \
        return timebase() - t0;                                    \
    }

#define PROBE_H(name, body) PROBE_AT(name, H_LINE, body)
#define PROBE_S(name, body) PROBE_AT(name, LINE_AT(37, 0), body)
#define PROBE_D(name, body) PROBE_AT(name, LINE_AT(40, 0), body)
#define PROBE_T(name, body) PROBE_AT(name, LINE_AT(50, 0), body)

PROBE_H(loop_addi_ld,    X8("addi 12,12,0\n" "ld 11,0(12)\n"))
PROBE_H(loop_addi_ld_c,  X8("addi 12,12,0\n" "ld 11,0(16)\n"))
PROBE_H(loop_addi_st,    X8("addi 12,12,0\n" "std 14,64(12)\n"))
PROBE_H(loop_addi_st_c,  X8("addi 12,12,0\n" "std 14,64(16)\n"))
PROBE_H(loop_ldu,        X8("ldu 11,0(12)\n"))
PROBE_H(loop_stdu,       X8("stdu 14,0(12)\n"))
PROBE_H(loop_ld_stx,     X8("ld 11,0(12)\n" "stdx 14,16,11\n"))
PROBE_H(loop_ld_ldx,     X8("ld 11,0(12)\n" "ldx 9,16,11\n"))
PROBE_H(loop_ld_add,     X8("ld 11,0(12)\n" "add 12,10,11\n"))
PROBE_H(loop_addi,       X8("addi 12,12,0\n"))
PROBE_S(loop_s_pa,       X8(PA))
PROBE_S(loop_s_p,        X8(P))
PROBE_S(loop_s_pa1,      X8(PAN(1)))
PROBE_S(loop_s_pa2,      X8(PAN(2)))
PROBE_S(loop_s_pa4,      X8(PAN(4)))
PROBE_S(loop_s_pa8,      X8(PAN(8)))
PROBE_S(loop_s_pa16,     X8(PAN(16)))
PROBE_S(loop_s_p4,       X8(P N(4)))
PROBE_S(loop_s_p16,      X8(P N(16)))
PROBE_D(loop_d_p,        X8(P))
PROBE_D(loop_d_pa,       X8(PA))
PROBE_D(loop_d_pa4,      X8(PAN(4)))
PROBE_D(loop_d_pa16,     X8(PAN(16)))
PROBE_T(loop_t_p,        X8(P))
PROBE_T(loop_t_pa,       X8(PA))
PROBE_D(loop_d_p4,       X8(P N(4)))

/* Link `count` lines into a ring: line k is line `set0 + k mod sets` of
 * the buffer, `k / sets` 8 KB steps on. Word 0 of each holds zero and
 * word 1 the next line's address. */
static void link_ring(unsigned set0, unsigned sets, unsigned count)
{
    unsigned k;
    for (k = 0; k < count; k++) {
        unsigned j = (k + 1) % count;
        volatile u64 *line =
            (volatile u64 *)(unsigned long)LINE_AT(set0 + k % sets, k / sets);
        line[0] = 0;
        line[1] = LINE_AT(set0 + j % sets, j / sets);
    }
}

int main(void)
{
    unsigned i;
    const u64 n = 1ull << ITER_LOG2;

    for (i = 0; i < PAYLOAD; i++)
        out[i] = 0;
    for (i = 0; i < BUF_BYTES / 8; i++)
        ((volatile u64 *)(unsigned long)EA(buf))[i] = 0;
    link_ring(37, 1, 8);
    link_ring(40, 8, 64);
    link_ring(50, 2, 16);

    TIMED(0, loop_addi_ld(n));
    TIMED(1, loop_addi_ld_c(n));
    TIMED(2, loop_addi_st(n));
    TIMED(3, loop_addi_st_c(n));
    TIMED(4, loop_ldu(n));
    TIMED(5, loop_stdu(n));
    TIMED(6, loop_ld_stx(n));
    TIMED(7, loop_ld_ldx(n));
    TIMED(8, loop_ld_add(n));
    TIMED(9, loop_addi(n));
    TIMED(10, loop_s_pa(n));
    TIMED(11, loop_s_p(n));
    TIMED(12, loop_s_pa1(n));
    TIMED(13, loop_s_pa2(n));
    TIMED(14, loop_s_pa4(n));
    TIMED(15, loop_s_pa8(n));
    TIMED(16, loop_s_pa16(n));
    TIMED(17, loop_s_p4(n));
    TIMED(18, loop_s_p16(n));
    TIMED(19, loop_d_p(n));
    TIMED(20, loop_d_pa(n));
    TIMED(21, loop_d_pa4(n));
    TIMED(22, loop_d_pa16(n));
    TIMED(23, loop_t_p(n));
    TIMED(24, loop_t_pa(n));
    TIMED(25, loop_d_p4(n));

    put(2 * LOOPS, EA(buf) & 0xFFFFull);
    put(2 * LOOPS + 1, REPS);
    put(2 * LOOPS + 2, ITER_LOG2);
    put(2 * LOOPS + 3, 0x50504D43ull);

    cgov_write_frame(out, PAYLOAD);
    return 0;
}
