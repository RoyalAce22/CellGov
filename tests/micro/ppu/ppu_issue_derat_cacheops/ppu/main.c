/* PPU probe: what dcbz, dcbf, dcbst and icbi cost in a 4 KB block that
 * the data ERAT does not hold, against the same instruction in a block it
 * holds, and what a touch of the same block right after each costs. Each
 * loop runs a fixed body ITER times between two time-base reads, REPS
 * times, and records the smallest and the largest delta. The loop branch
 * is bdnz.
 *
 * The data ERAT has 32 classes of 2 ways, and the low 5 bits of an
 * address's 4 KB block number pick the class. A user page is 64 KB or
 * 1 MB, so the effective and the real address agree in the low 16 bits.
 * Every buffer is 64 KB aligned.
 *
 *   H   one line of buffer A in L1 set 5. Every pass loads it twice, so
 *       each load of H hits the L1.
 *   M   4 sites of a 512 KB buffer 128 KB apart, each 12 KB into its
 *       128 KB. The 4 blocks share 1 ERAT class, so each first access of
 *       a site's block in a pass misses the ERAT. The operation's line
 *       is the site; the touched line is 2 KB after it, in the same block.
 *   J   4 sites of a 32 KB area 8 KB apart, each 4 KB into its 8 KB. The
 *       4 blocks are in 4 classes, so each access hits the ERAT. The
 *       lines are placed as M's.
 *
 * No block of M or J shares an ERAT class with H's block.
 *
 * r12 is the chain: r10 holds H, H holds zero, and a load on the chain
 * is followed by `add 12,10,11`, so r12 stays H and the next load's
 * address waits for the one before.
 *
 *   P    = ld 11,0(12); add 12,10,11                       H
 *   AN   = addis 25,25,1; rlwinm 25,25,0,13,31              no site
 *   AM   = addis 20,20,2; rlwinm 20,20,0,13,31              next M site
 *   AJ   = addi 26,26,8192; rlwinm 26,26,0,17,31            next J site
 *   X(M) = <op> 21,20      X(J) = <op> 23,26                the site's line
 *   T(M) = dcbt 22,20      T(J) = dcbt 24,26                the touched line
 *   W(k) = k x mulld 12,12,15                              (r15 = 1)
 *
 *   loop
 *   0   P nop    nop    AN P W(40)
 *   1   P nop    T(M)   AM P W(40)
 *   2   P nop    T(J)   AJ P W(40)
 *   3   P dcbz   nop    AM P W(40)    on M
 *   4   P dcbz   nop    AJ P W(40)    on J
 *   5   P dcbz   T(M)   AM P W(40)
 *   6   P dcbz   T(J)   AJ P W(40)
 *   7   P dcbf   nop    AM P W(40)
 *   8   P dcbf   nop    AJ P W(40)
 *   9   P dcbf   T(M)   AM P W(40)
 *   10  P dcbf   T(J)   AJ P W(40)
 *   11  P dcbst  nop    AM P W(40)
 *   12  P dcbst  nop    AJ P W(40)
 *   13  P dcbst  T(M)   AM P W(40)
 *   14  P dcbst  T(J)   AJ P W(40)
 *   15  P icbi   nop    AM P W(40)
 *   16  P icbi   nop    AJ P W(40)
 *   17  P icbi   T(M)   AM P W(40)
 *   18  P icbi   T(J)   AJ P W(40)
 *   19  P nop    nop    AN P W(40)    loop 0 again, last
 *
 * The offsets carry over from run to run.
 *
 * Payload: big-endian u64 words. Loop i's smallest delta is word 2i and
 * its largest word 2i + 1.
 *   word
 *  40  the low 16 bits of the buffers' addresses, ORed (0)
 *  41  REPS
 *  42  log2 of ITER
 *  43  0x5050434f ("PPCO"): the probe wrote every word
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
#define REPS      9
#define ITER_LOG2 12

#define LINE      128
#define A_BYTES   (64u * 1024u)
#define M_BYTES   (512u * 1024u)
#define J_BYTES   (64u * 1024u)
#define M_SITE    0x3000u
#define J_SITE    0x1000u
#define TOUCH     0x800u

static volatile unsigned char out[PAYLOAD] __attribute__((aligned(128)));

static unsigned char a_buf[A_BYTES] __attribute__((aligned(65536)));
static unsigned char m_buf[M_BYTES] __attribute__((aligned(65536)));
static unsigned char j_buf[J_BYTES] __attribute__((aligned(65536)));
static u64 m_off;
static u64 j_off;
static u64 n_off;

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

#define P   "ld 11,0(12)\n" "add 12,10,11\n"
#define AN  "addis 25,25,1\n" "rlwinm 25,25,0,13,31\n"
#define AM  "addis 20,20,2\n" "rlwinm 20,20,0,13,31\n"
#define AJ  "addi 26,26,8192\n" "rlwinm 26,26,0,17,31\n"
#define XM(op) op " 21,20\n"
#define XJ(op) op " 23,26\n"
#define TM  "dcbt 22,20\n"
#define TJ  "dcbt 24,26\n"
#define NOP "nop\n"
#define W(k) ".rept " #k "\n" "mulld 12,12,15\n" ".endr\n"

#define PROBE(name, a, b, adv)                                          \
    static u64 __attribute__((noinline)) name(u64 n)                    \
    {                                                                   \
        register u64 h __asm__("10") = EA(a_buf) + 5u * LINE;           \
        register u64 p __asm__("12") = EA(a_buf) + 5u * LINE;           \
        register u64 one __asm__("15") = 1;                             \
        register u64 m_o __asm__("20") = m_off;                         \
        register u64 m_x __asm__("21") = EA(m_buf) + M_SITE;            \
        register u64 m_t __asm__("22") = EA(m_buf) + M_SITE + TOUCH;    \
        register u64 j_x __asm__("23") = EA(j_buf) + J_SITE;            \
        register u64 j_t __asm__("24") = EA(j_buf) + J_SITE + TOUCH;    \
        register u64 n_o __asm__("25") = n_off;                         \
        register u64 j_o __asm__("26") = j_off;                         \
        u64 t0 = timebase();                                            \
        __asm__ volatile (                                              \
            LOOP_BEGIN P a b adv P W(40) LOOP_END                       \
            : "+r"(p), "+r"(m_o), "+r"(n_o), "+r"(j_o)                  \
            : [n] "r"(n), "r"(h), "r"(one), "r"(m_x), "r"(m_t),         \
              "r"(j_x), "r"(j_t)                                        \
            : "r11", "ctr", "memory");                                  \
        m_off = m_o;                                                    \
        n_off = n_o;                                                    \
        j_off = j_o;                                                    \
        return timebase() - t0;                                         \
    }

PROBE(loop_base, NOP, NOP, AN)
PROBE(loop_tm, NOP, TM, AM)
PROBE(loop_tj, NOP, TJ, AJ)
PROBE(loop_zm, XM("dcbz"), NOP, AM)
PROBE(loop_zj, XJ("dcbz"), NOP, AJ)
PROBE(loop_ztm, XM("dcbz"), TM, AM)
PROBE(loop_ztj, XJ("dcbz"), TJ, AJ)
PROBE(loop_fm, XM("dcbf"), NOP, AM)
PROBE(loop_fj, XJ("dcbf"), NOP, AJ)
PROBE(loop_ftm, XM("dcbf"), TM, AM)
PROBE(loop_ftj, XJ("dcbf"), TJ, AJ)
PROBE(loop_sm, XM("dcbst"), NOP, AM)
PROBE(loop_sj, XJ("dcbst"), NOP, AJ)
PROBE(loop_stm, XM("dcbst"), TM, AM)
PROBE(loop_stj, XJ("dcbst"), TJ, AJ)
PROBE(loop_im, XM("icbi"), NOP, AM)
PROBE(loop_ij, XJ("icbi"), NOP, AJ)
PROBE(loop_itm, XM("icbi"), TM, AM)
PROBE(loop_itj, XJ("icbi"), TJ, AJ)

int main(void)
{
    unsigned i;
    const u64 n = 1ull << ITER_LOG2;

    for (i = 0; i < PAYLOAD; i++)
        out[i] = 0;

    TIMED(0, loop_base(n));
    TIMED(1, loop_tm(n));
    TIMED(2, loop_tj(n));
    TIMED(3, loop_zm(n));
    TIMED(4, loop_zj(n));
    TIMED(5, loop_ztm(n));
    TIMED(6, loop_ztj(n));
    TIMED(7, loop_fm(n));
    TIMED(8, loop_fj(n));
    TIMED(9, loop_ftm(n));
    TIMED(10, loop_ftj(n));
    TIMED(11, loop_sm(n));
    TIMED(12, loop_sj(n));
    TIMED(13, loop_stm(n));
    TIMED(14, loop_stj(n));
    TIMED(15, loop_im(n));
    TIMED(16, loop_ij(n));
    TIMED(17, loop_itm(n));
    TIMED(18, loop_itj(n));
    TIMED(19, loop_base(n));

    put(2 * LOOPS, (EA(a_buf) | EA(m_buf) | EA(j_buf)) & 0xFFFFull);
    put(2 * LOOPS + 1, REPS);
    put(2 * LOOPS + 2, ITER_LOG2);
    put(2 * LOOPS + 3, 0x5050434full);

    cgov_write_frame(out, PAYLOAD);
    return 0;
}
