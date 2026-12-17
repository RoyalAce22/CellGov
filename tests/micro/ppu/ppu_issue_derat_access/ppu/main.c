/* PPU probe: what a load or a store in a 4 KB block that the data ERAT
 * does not hold costs, against the same access in a block it holds.
 * Each loop runs a fixed body ITER times between two time-base reads,
 * REPS times, and records the smallest and the largest delta. The loop
 * branch is bdnz.
 *
 * The data ERAT has 32 classes of 2 ways, and the low 5 bits of an
 * address's 4 KB block number pick the class. A user page is 64 KB or
 * 1 MB, so the effective and the real address agree in the low 16 bits.
 * Every buffer is 64 KB aligned. Every line except H is in L1 set 37.
 *
 *   H   one line of buffer A in L1 set 5. Every pass loads it twice, so
 *       each load of H hits the L1.
 *   N   8 lines of a 512 KB buffer 64 KB apart: each load misses the L1
 *       and hits the L2. The 8 blocks share 2 ERAT classes, 4 to a
 *       class, so each access misses the ERAT.
 *   M   8 lines of a 64 KB buffer 8 KB apart: each load misses the L1
 *       and hits the L2. The 8 blocks are in 8 classes, so each access
 *       hits the ERAT.
 *   K   4 lines of a 512 KB buffer 128 KB apart: the 4 lines fill the
 *       set's 4 ways, so each load hits the L1. The 4 blocks share 1
 *       ERAT class, so each access misses the ERAT.
 *   J   4 lines of a 32 KB buffer 8 KB apart: each load hits the L1,
 *       and each access hits the ERAT.
 *   SN  N's layout in its own buffer, for stores.
 *   SM  M's layout in its own buffer, for stores.
 *
 * r12 is the chain: r10 holds H, each line holds zero, and a load on the
 * chain is followed by `add 12,10,11`, so r12 stays H and the next load's
 * address waits for the one before. r11 holds zero after each load of H,
 * and each store writes r11.
 *
 *   P   = ld 11,0(12); add 12,10,11                        H
 *   TN  = nop; addis 25,25,1; rlwinm 25,25,0,13,31
 *   LN  = ldx 11,21,20; add 12,10,11;
 *         addis 20,20,1; rlwinm 20,20,0,13,31              N, on the chain
 *   LM  = ldx 11,22,26; add 12,10,11;
 *         addi 26,26,8192; rlwinm 26,26,0,16,31            M, on the chain
 *   IN  = ldx 16,21,20; addis 20,20,1; rlwinm 20,20,0,13,31  N, r16 unused
 *   IM  = ldx 16,22,26; addi 26,26,8192; rlwinm 26,26,0,16,31  M, r16 unused
 *   KN  = ldx 11,29,19; add 12,10,11;
 *         addis 19,19,2; rlwinm 19,19,0,13,31              K, on the chain
 *   KM  = ldx 11,30,18; add 12,10,11;
 *         addi 18,18,8192; rlwinm 18,18,0,17,31            J, on the chain
 *   SN  = stdx 11,23,17; addis 17,17,1; rlwinm 17,17,0,13,31  SN
 *   SM  = stdx 11,24,27; addi 27,27,8192; rlwinm 27,27,0,16,31  SM
 *   W(k) = k x mulld 12,12,15                              (r15 = 1)
 *
 *   loop
 *   0   P TN P W(40)
 *   1   P LN P W(40)
 *   2   P LM P W(40)
 *   3   P IN P W(40)
 *   4   P IM P W(40)
 *   5   P KN P W(40)
 *   6   P KM P W(40)
 *   7   P SN P W(40)
 *   8   P SM P W(40)
 *   9   P TN P W(40)    loop 0 again, last
 *
 * The offsets carry over from run to run.
 *
 * Payload: big-endian u64 words. Loop i's smallest delta is word 2i and
 * its largest word 2i + 1.
 *   word
 *  20  the low 16 bits of the seven buffers' addresses, ORed (0)
 *  21  REPS
 *  22  log2 of ITER
 *  23  0x50504541 ("PPEA"): the probe wrote every word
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
#define N_BYTES   (512u * 1024u)
#define M_BYTES   (64u * 1024u)
#define K_BYTES   (512u * 1024u)
#define J_BYTES   (32u * 1024u)

static volatile unsigned char out[PAYLOAD] __attribute__((aligned(128)));

static unsigned char a_buf[A_BYTES] __attribute__((aligned(65536)));
static unsigned char n_buf[N_BYTES] __attribute__((aligned(65536)));
static unsigned char m_buf[M_BYTES] __attribute__((aligned(65536)));
static unsigned char k_buf[K_BYTES] __attribute__((aligned(65536)));
static unsigned char j_buf[J_BYTES] __attribute__((aligned(65536)));
static unsigned char sn_buf[N_BYTES] __attribute__((aligned(65536)));
static unsigned char sm_buf[M_BYTES] __attribute__((aligned(65536)));
static u64 n_off;
static u64 m_off;
static u64 k_off;
static u64 j_off;
static u64 sn_off;
static u64 sm_off;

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
#define LN "ldx 11,21,20\n" "add 12,10,11\n" \
           "addis 20,20,1\n" "rlwinm 20,20,0,13,31\n"
#define LM "ldx 11,22,26\n" "add 12,10,11\n" \
           "addi 26,26,8192\n" "rlwinm 26,26,0,16,31\n"
#define IN "ldx 16,21,20\n" "addis 20,20,1\n" "rlwinm 20,20,0,13,31\n"
#define IM "ldx 16,22,26\n" "addi 26,26,8192\n" "rlwinm 26,26,0,16,31\n"
#define KN "ldx 11,29,19\n" "add 12,10,11\n" \
           "addis 19,19,2\n" "rlwinm 19,19,0,13,31\n"
#define KM "ldx 11,30,18\n" "add 12,10,11\n" \
           "addi 18,18,8192\n" "rlwinm 18,18,0,17,31\n"
#define SN "stdx 11,23,17\n" "addis 17,17,1\n" "rlwinm 17,17,0,13,31\n"
#define SM "stdx 11,24,27\n" "addi 27,27,8192\n" "rlwinm 27,27,0,16,31\n"
#define W(k) ".rept " #k "\n" "mulld 12,12,15\n" ".endr\n"

#define PROBE(name, x)                                                  \
    static u64 __attribute__((noinline)) name(u64 n)                    \
    {                                                                   \
        register u64 h __asm__("10") = EA(a_buf) + 5u * LINE;           \
        register u64 p __asm__("12") = EA(a_buf) + 5u * LINE;           \
        register u64 one __asm__("15") = 1;                             \
        register u64 so __asm__("17") = sn_off;                         \
        register u64 jo __asm__("18") = j_off;                          \
        register u64 ko __asm__("19") = k_off;                          \
        register u64 no __asm__("20") = n_off;                          \
        register u64 nb __asm__("21") = EA(n_buf) + SET;                \
        register u64 mb __asm__("22") = EA(m_buf) + SET;                \
        register u64 sb __asm__("23") = EA(sn_buf) + SET;               \
        register u64 tb __asm__("24") = EA(sm_buf) + SET;               \
        register u64 mo __asm__("26") = m_off;                          \
        register u64 to __asm__("27") = sm_off;                         \
        register u64 kb __asm__("29") = EA(k_buf) + SET;                \
        register u64 jb __asm__("30") = EA(j_buf) + SET;                \
        u64 t0 = timebase();                                            \
        __asm__ volatile (                                              \
            LOOP_BEGIN P x P W(40) LOOP_END                             \
            : "+r"(p), "+r"(so), "+r"(jo), "+r"(ko), "+r"(no),          \
              "+r"(mo), "+r"(to)                                        \
            : [n] "r"(n), "r"(h), "r"(one), "r"(nb), "r"(mb), "r"(sb),  \
              "r"(tb), "r"(kb), "r"(jb)                                 \
            : "r11", "r16", "r25", "ctr", "memory");                    \
        sn_off = so;                                                    \
        j_off = jo;                                                     \
        k_off = ko;                                                     \
        n_off = no;                                                     \
        m_off = mo;                                                     \
        sm_off = to;                                                    \
        return timebase() - t0;                                         \
    }

PROBE(loop_tn, TN)
PROBE(loop_ln, LN)
PROBE(loop_lm, LM)
PROBE(loop_in, IN)
PROBE(loop_im, IM)
PROBE(loop_kn, KN)
PROBE(loop_km, KM)
PROBE(loop_sn, SN)
PROBE(loop_sm, SM)

int main(void)
{
    unsigned i;
    const u64 n = 1ull << ITER_LOG2;

    for (i = 0; i < PAYLOAD; i++)
        out[i] = 0;

    TIMED(0, loop_tn(n));
    TIMED(1, loop_ln(n));
    TIMED(2, loop_lm(n));
    TIMED(3, loop_in(n));
    TIMED(4, loop_im(n));
    TIMED(5, loop_kn(n));
    TIMED(6, loop_km(n));
    TIMED(7, loop_sn(n));
    TIMED(8, loop_sm(n));
    TIMED(9, loop_tn(n));

    put(2 * LOOPS,
        (EA(a_buf) | EA(n_buf) | EA(m_buf) | EA(k_buf) | EA(j_buf) |
         EA(sn_buf) | EA(sm_buf)) & 0xFFFFull);
    put(2 * LOOPS + 1, REPS);
    put(2 * LOOPS + 2, ITER_LOG2);
    put(2 * LOOPS + 3, 0x50504541ull);

    cgov_write_frame(out, PAYLOAD);
    return 0;
}
