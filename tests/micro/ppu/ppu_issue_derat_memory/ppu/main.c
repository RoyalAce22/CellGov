/* PPU probe: what a store, a load of a line that misses the L2, and a
 * load across a 4 KB block boundary cost when the data ERAT does not hold
 * their 4 KB blocks, against the same access in blocks it holds. Each
 * loop runs a fixed body ITER times between two time-base reads, REPS
 * times, and records the smallest and the largest delta. The loop branch
 * is bdnz.
 *
 * The data ERAT has 32 classes of 2 ways, and the low 5 bits of an
 * address's 4 KB block number pick the class. A user page is 64 KB or
 * 1 MB, so the effective and the real address agree in the low 16 bits.
 * Every buffer is 64 KB aligned.
 *
 *   H    one line of buffer A in L1 set 5. Every pass loads it twice, so
 *        each load of H hits the L1.
 *   SK   4 lines of a 512 KB buffer 128 KB apart in L1 set 37: the 4 lines
 *        fill the set's 4 ways, and the program loads each before the
 *        timed loops, so each store hits the L1. The 4 blocks share 1
 *        ERAT class, so each store misses the ERAT.
 *   SJ   4 lines of a 32 KB buffer 8 KB apart in L1 set 37: loaded
 *        before the timed loops, each store hits the L1 and the ERAT.
 *   BN   an 8 MB buffer, stepped by 4224 bytes (33 lines) a pass and
 *        wrapped: each pass stores to a line that no cache holds, in a
 *        block that the ERAT does not hold.
 *   BS   an 8 MB buffer, stepped by 128 bytes a pass and wrapped: each
 *        store goes to a line that no cache holds. 31 of 32 stores are in
 *        a block that the ERAT holds.
 *   LB   BN's walk of its own buffer, for loads whose result no
 *        instruction uses.
 *   LS   BS's walk of its own buffer, for loads whose result no
 *        instruction uses.
 *   XN   4 sites of a 512 KB buffer 128 KB apart. Each site is one
 *        doubleword across the 4 KB boundary 4096 bytes in, in L1 sets 31
 *        and 32 (4 ways each), loaded before the timed loops. The 8
 *        blocks share 2 ERAT classes, 4 to a class, so each access
 *        misses the ERAT twice.
 *   XJ   4 sites of a 64 KB buffer 8 KB apart. Each site is one
 *        doubleword across a 4 KB boundary, in L1 sets 63 and 0, loaded
 *        before the timed loops. The 8 blocks are in 8 classes, so each
 *        access hits the ERAT twice.
 *
 * r12 is the chain: r10 holds H, each line holds zero, and a load on the
 * chain is followed by `add 12,10,11`, so r12 stays H and the next load's
 * address waits for the one before. r11 holds zero after each load of H,
 * and each store writes r11.
 *
 *   P   = ld 11,0(12); add 12,10,11                        H
 *   TN  = nop; addis 25,25,1; rlwinm 25,25,0,13,31
 *   SK  = stdx 11,21,20; addis 20,20,2; rlwinm 20,20,0,13,31
 *   SJ  = stdx 11,22,26; addi 26,26,8192; rlwinm 26,26,0,17,31
 *   BN  = stdx 11,23,17; addi 17,17,4224; rlwinm 17,17,0,9,31
 *   BS  = stdx 11,24,27; addi 27,27,128; rlwinm 27,27,0,9,31
 *   LB  = ldx 16,29,19; addi 19,19,4224; rlwinm 19,19,0,9,31
 *   LS  = ldx 16,30,18; addi 18,18,128; rlwinm 18,18,0,9,31
 *   XN  = ldx 11,31,28; add 12,10,11;
 *         addis 28,28,2; rlwinm 28,28,0,13,31
 *   XJ  = ldx 11,9,8; add 12,10,11;
 *         addi 8,8,8192; rlwinm 8,8,0,17,31
 *   W(k) = k x mulld 12,12,15                              (r15 = 1)
 *
 *   loop
 *   0   P TN P W(40)
 *   1   P SK P W(40)
 *   2   P SJ P W(40)
 *   3   P BN P W(40)
 *   4   P BS P W(40)
 *   5   P LB P W(40)
 *   6   P LS P W(40)
 *   7   P XN P W(40)
 *   8   P XJ P W(40)
 *   9   P TN P W(40)    loop 0 again, last
 *
 * The offsets carry over from run to run.
 *
 * Payload: big-endian u64 words. Loop i's smallest delta is word 2i and
 * its largest word 2i + 1.
 *   word
 *  20  the low 16 bits of the buffers' addresses, ORed (0)
 *  21  REPS
 *  22  log2 of ITER
 *  23  0x5050454d ("PPEM"): the probe wrote every word
 */

#include <sys/process.h>
#include <sys/tty.h>

#include "cgov_lv2.h"
#include "cgov_ppu.h"
#include "cgov_out.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define LOOPS     10
#define WORDS     (2 * LOOPS + 4)
#define PAYLOAD   (WORDS * 8)
#define REPS      9
#define ITER_LOG2 12

#define LINE      128
#define SET       (37u * LINE)
#define A_BYTES   (64u * 1024u)
#define SK_BYTES  (512u * 1024u)
#define SJ_BYTES  (64u * 1024u)
#define B_BYTES   (8u * 1024u * 1024u)
#define XN_BYTES  (512u * 1024u + 64u * 1024u)
#define XJ_BYTES  (64u * 1024u)

static volatile unsigned char out[PAYLOAD] __attribute__((aligned(128)));

static unsigned char a_buf[A_BYTES] __attribute__((aligned(65536)));
static unsigned char sk_buf[SK_BYTES] __attribute__((aligned(65536)));
static unsigned char sj_buf[SJ_BYTES] __attribute__((aligned(65536)));
static unsigned char bn_buf[B_BYTES] __attribute__((aligned(65536)));
static unsigned char bs_buf[B_BYTES] __attribute__((aligned(65536)));
static unsigned char lb_buf[B_BYTES] __attribute__((aligned(65536)));
static unsigned char ls_buf[B_BYTES] __attribute__((aligned(65536)));
static unsigned char xn_buf[XN_BYTES] __attribute__((aligned(65536)));
static unsigned char xj_buf[XJ_BYTES] __attribute__((aligned(65536)));
static u64 sk_off;
static u64 sj_off;
static u64 bn_off;
static u64 bs_off;
static u64 lb_off;
static u64 ls_off;
static u64 xn_off;
static u64 xj_off;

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

#define P  "ld 11,0(12)\n" "add 12,10,11\n"
#define TN "nop\n" "addis 25,25,1\n" "rlwinm 25,25,0,13,31\n"
#define SK "stdx 11,21,20\n" "addis 20,20,2\n" "rlwinm 20,20,0,13,31\n"
#define SJ "stdx 11,22,26\n" "addi 26,26,8192\n" "rlwinm 26,26,0,17,31\n"
#define BN "stdx 11,23,17\n" "addi 17,17,4224\n" "rlwinm 17,17,0,9,31\n"
#define BS "stdx 11,24,27\n" "addi 27,27,128\n" "rlwinm 27,27,0,9,31\n"
#define LB "ldx 16,29,19\n" "addi 19,19,4224\n" "rlwinm 19,19,0,9,31\n"
#define LS "ldx 16,30,18\n" "addi 18,18,128\n" "rlwinm 18,18,0,9,31\n"
#define XN "ldx 11,31,28\n" "add 12,10,11\n" \
           "addis 28,28,2\n" "rlwinm 28,28,0,13,31\n"
#define XJ "ldx 11,9,8\n" "add 12,10,11\n" \
           "addi 8,8,8192\n" "rlwinm 8,8,0,17,31\n"
#define W(k) ".rept " #k "\n" "mulld 12,12,15\n" ".endr\n"

#define PROBE(name, x)                                                  \
    static u64 __attribute__((noinline)) name(u64 n)                    \
    {                                                                   \
        register u64 h __asm__("10") = EA(a_buf) + 5u * LINE;           \
        register u64 p __asm__("12") = EA(a_buf) + 5u * LINE;           \
        register u64 one __asm__("15") = 1;                             \
        register u64 ls_o __asm__("18") = ls_off;                       \
        register u64 lb_o __asm__("19") = lb_off;                       \
        register u64 sk_o __asm__("20") = sk_off;                       \
        register u64 bn_o __asm__("17") = bn_off;                       \
        register u64 sk_b __asm__("21") = EA(sk_buf) + SET;             \
        register u64 sj_b __asm__("22") = EA(sj_buf) + SET;             \
        register u64 bn_b __asm__("23") = EA(bn_buf);                   \
        register u64 bs_b __asm__("24") = EA(bs_buf);                   \
        register u64 sj_o __asm__("26") = sj_off;                       \
        register u64 bs_o __asm__("27") = bs_off;                       \
        register u64 xn_o __asm__("28") = xn_off;                       \
        register u64 lb_b __asm__("29") = EA(lb_buf);                   \
        register u64 ls_b __asm__("30") = EA(ls_buf);                   \
        register u64 xn_b __asm__("31") = EA(xn_buf) + 4092u;           \
        register u64 xj_b __asm__("9") = EA(xj_buf) + 8188u;            \
        register u64 xj_o __asm__("8") = xj_off;                        \
        u64 t0 = timebase();                                            \
        __asm__ volatile (                                              \
            LOOP_BEGIN P x P W(40) LOOP_END                             \
            : "+r"(p), "+r"(ls_o), "+r"(lb_o), "+r"(sk_o),              \
              "+r"(bn_o), "+r"(sj_o), "+r"(bs_o), "+r"(xn_o),           \
              "+r"(xj_o)                                                \
            : [n] "r"(n), "r"(h), "r"(one), "r"(sk_b), "r"(sj_b),       \
              "r"(bn_b), "r"(bs_b), "r"(lb_b), "r"(ls_b), "r"(xn_b),    \
              "r"(xj_b)                                                 \
            : "r11", "r16", "r25", "ctr", "memory");                    \
        ls_off = ls_o;                                                  \
        lb_off = lb_o;                                                  \
        sk_off = sk_o;                                                  \
        bn_off = bn_o;                                                  \
        sj_off = sj_o;                                                  \
        bs_off = bs_o;                                                  \
        xn_off = xn_o;                                                  \
        xj_off = xj_o;                                                  \
        return timebase() - t0;                                         \
    }

PROBE(loop_tn, TN)
PROBE(loop_sk, SK)
PROBE(loop_sj, SJ)
PROBE(loop_bn, BN)
PROBE(loop_bs, BS)
PROBE(loop_lb, LB)
PROBE(loop_ls, LS)
PROBE(loop_xn, XN)
PROBE(loop_xj, XJ)

/* Load the byte at `p`, so its line is in the L1 and its block in the
 * ERAT. */
static void touch(const unsigned char *p)
{
    (void)*(volatile const unsigned char *)p;
}

int main(void)
{
    unsigned i;
    const u64 n = 1ull << ITER_LOG2;

    for (i = 0; i < PAYLOAD; i++)
        out[i] = 0;

    /* The L1-held lines the stores and the crossing loads use. */
    for (i = 0; i < 4; i++) {
        touch(sk_buf + SET + i * 128u * 1024u);
        touch(sj_buf + SET + i * 8192u);
        touch(xn_buf + 4095u + i * 128u * 1024u);
        touch(xn_buf + 4096u + i * 128u * 1024u);
        touch(xj_buf + 8191u + i * 8192u);
        touch(xj_buf + 8192u + i * 8192u);
    }

    TIMED(0, loop_tn(n));
    TIMED(1, loop_sk(n));
    TIMED(2, loop_sj(n));
    TIMED(3, loop_bn(n));
    TIMED(4, loop_bs(n));
    TIMED(5, loop_lb(n));
    TIMED(6, loop_ls(n));
    TIMED(7, loop_xn(n));
    TIMED(8, loop_xj(n));
    TIMED(9, loop_tn(n));

    put(2 * LOOPS,
        (EA(a_buf) | EA(sk_buf) | EA(sj_buf) | EA(bn_buf) | EA(bs_buf) |
         EA(lb_buf) | EA(ls_buf) | EA(xn_buf) | EA(xj_buf)) & 0xFFFFull);
    put(2 * LOOPS + 1, REPS);
    put(2 * LOOPS + 2, ITER_LOG2);
    put(2 * LOOPS + 3, 0x5050454dull);

    cgov_write_frame(out, PAYLOAD);
    return 0;
}
