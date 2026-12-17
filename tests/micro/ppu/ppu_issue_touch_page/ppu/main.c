/* PPU probe: whether what a touch of a memory line costs follows its L1
 * set or its page, and what a load of an L2 line in a new page costs.
 * Each loop runs a fixed body ITER times between two time-base reads,
 * REPS times, and records the smallest and the largest delta. The loop
 * branch is bdnz.
 *
 * The L1 picks a line's set from address bits 7 to 12 and the L2 from
 * bits 7 to 15. A user page is 64 KB or 1 MB, so the effective and the
 * real address agree in those bits. Every buffer is 64 KB aligned.
 *
 *   H   one line of buffer A in L1 set 5. Every pass loads it twice, so
 *       each load of H hits the L1.
 *   S   lines of an 8 MB buffer 64 KB apart, in L1 set 37: each touch
 *       reaches memory and is in a 4 KB page the touch before did not
 *       use.
 *   Q   the same lines in L1 set 21, which no load uses.
 *   O   lines of a 4 MB buffer 256 bytes apart, in even L1 sets, which
 *       no load uses: each touch reaches memory, and 16 touches in turn
 *       use one 4 KB page.
 *   N   8 lines of a 512 KB buffer 64 KB apart, in L1 set 37 and L2 set
 *       37: each load of the next one misses the L1, hits the L2, and is
 *       in a 4 KB page the 3 loads before did not use.
 *   M   8 lines of a 64 KB buffer 8 KB apart, in L1 set 37: each load of
 *       the next one misses the L1 and hits the L2, and the 8 lines use
 *       8 pages.
 *
 * r12 is the chain: r10 holds H, each line holds zero, and each load is
 * followed by `add 12,10,11`, so r12 stays H and the next load's
 * address waits for the one before.
 *
 *   P   = ld 11,0(12); add 12,10,11                       H
 *   TN  = nop; addis 25,25,1; rlwinm 25,25,0,9,31
 *   TS  = dcbt 24,25; addis 25,25,1; rlwinm 25,25,0,9,31  S
 *   TQ  = dcbt 23,25; addis 25,25,1; rlwinm 25,25,0,9,31  Q
 *   TO  = dcbt 28,27; addi 27,27,256; rlwinm 27,27,0,10,31  O
 *   LN  = ldx 11,21,20; add 12,10,11;
 *         addis 20,20,1; rlwinm 20,20,0,13,31             N
 *   LM  = ldx 11,22,26; add 12,10,11;
 *         addi 26,26,8192; rlwinm 26,26,0,16,31           M
 *   W(k) = k x mulld 12,12,15                             (r15 = 1)
 *
 *   loop
 *   0   P TN P W(40)
 *   1   P TS P W(40)
 *   2   P TQ P W(40)
 *   3   P TO P W(40)
 *   4   P LN P W(40)
 *   5   P LM P W(40)
 *   6   P TN P W(40)    loop 0 again, last
 *
 * The offsets carry over from run to run.
 *
 * Payload: big-endian u64 words. Loop i's smallest delta is word 2i and
 * its largest word 2i + 1.
 *   word
 *  14  the low 16 bits of the five buffers' addresses, ORed (0)
 *  15  REPS
 *  16  log2 of ITER
 *  17  0x50505450 ("PPTP"): the probe wrote every word
 */

#include <sys/process.h>
#include <sys/tty.h>

#include "cgov_lv2.h"
#include "cgov_ppu.h"
#include "cgov_out.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define LOOPS     7
#define WORDS     (2 * LOOPS + 4)
#define PAYLOAD   (WORDS * 8)
#define REPS      9
#define ITER_LOG2 12

#define LINE      128
#define A_BYTES   (64u * 1024u)
#define S_BYTES   (8u * 1024u * 1024u + 64u * 1024u)
#define O_BYTES   (4u * 1024u * 1024u + 64u * 1024u)
#define N_BYTES   (512u * 1024u)
#define M_BYTES   (64u * 1024u)

static volatile unsigned char out[PAYLOAD] __attribute__((aligned(128)));

static unsigned char a_buf[A_BYTES] __attribute__((aligned(65536)));
static unsigned char s_buf[S_BYTES] __attribute__((aligned(65536)));
static unsigned char o_buf[O_BYTES] __attribute__((aligned(65536)));
static unsigned char n_buf[N_BYTES] __attribute__((aligned(65536)));
static unsigned char m_buf[M_BYTES] __attribute__((aligned(65536)));
static u64 s_off;
static u64 o_off;
static u64 n_off;
static u64 m_off;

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
#define TN "nop\n" "addis 25,25,1\n" "rlwinm 25,25,0,9,31\n"
/* dcbt r24,r25 */
#define TS ".long 0x7c18ca2c\n" "addis 25,25,1\n" "rlwinm 25,25,0,9,31\n"
/* dcbt r23,r25 */
#define TQ ".long 0x7c17ca2c\n" "addis 25,25,1\n" "rlwinm 25,25,0,9,31\n"
/* dcbt r28,r27 */
#define TO ".long 0x7c1cda2c\n" "addi 27,27,256\n" "rlwinm 27,27,0,10,31\n"
#define LN "ldx 11,21,20\n" "add 12,10,11\n" \
           "addis 20,20,1\n" "rlwinm 20,20,0,13,31\n"
#define LM "ldx 11,22,26\n" "add 12,10,11\n" \
           "addi 26,26,8192\n" "rlwinm 26,26,0,16,31\n"
#define W(k) ".rept " #k "\n" "mulld 12,12,15\n" ".endr\n"

#define PROBE(name, x)                                                  \
    static u64 __attribute__((noinline)) name(u64 n)                    \
    {                                                                   \
        register u64 h __asm__("10") = EA(a_buf) + 5u * LINE;           \
        register u64 p __asm__("12") = EA(a_buf) + 5u * LINE;           \
        register u64 one __asm__("15") = 1;                             \
        register u64 no __asm__("20") = n_off;                          \
        register u64 nb __asm__("21") = EA(n_buf) + 37u * LINE;         \
        register u64 mb __asm__("22") = EA(m_buf) + 37u * LINE;         \
        register u64 qb __asm__("23") = EA(s_buf) + 32768u + 21u * LINE; \
        register u64 sb __asm__("24") = EA(s_buf) + 32768u + 37u * LINE; \
        register u64 so __asm__("25") = s_off;                          \
        register u64 mo __asm__("26") = m_off;                          \
        register u64 oo __asm__("27") = o_off;                          \
        register u64 ob __asm__("28") = EA(o_buf);                      \
        u64 t0 = timebase();                                            \
        __asm__ volatile (                                              \
            LOOP_BEGIN P x P W(40) LOOP_END                             \
            : "+r"(p), "+r"(no), "+r"(so), "+r"(mo), "+r"(oo)           \
            : [n] "r"(n), "r"(h), "r"(one), "r"(nb), "r"(mb), "r"(qb),  \
              "r"(sb), "r"(ob)                                          \
            : "r11", "ctr", "memory");                                  \
        n_off = no;                                                     \
        s_off = so;                                                     \
        m_off = mo;                                                     \
        o_off = oo;                                                     \
        return timebase() - t0;                                         \
    }

PROBE(loop_tn, TN)
PROBE(loop_ts, TS)
PROBE(loop_tq, TQ)
PROBE(loop_to, TO)
PROBE(loop_ln, LN)
PROBE(loop_lm, LM)

int main(void)
{
    unsigned i;
    const u64 n = 1ull << ITER_LOG2;

    for (i = 0; i < PAYLOAD; i++)
        out[i] = 0;

    TIMED(0, loop_tn(n));
    TIMED(1, loop_ts(n));
    TIMED(2, loop_tq(n));
    TIMED(3, loop_to(n));
    TIMED(4, loop_ln(n));
    TIMED(5, loop_lm(n));
    TIMED(6, loop_tn(n));

    put(2 * LOOPS,
        (EA(a_buf) | EA(s_buf) | EA(o_buf) | EA(n_buf) | EA(m_buf)) & 0xFFFFull);
    put(2 * LOOPS + 1, REPS);
    put(2 * LOOPS + 2, ITER_LOG2);
    put(2 * LOOPS + 3, 0x50505450ull);

    cgov_write_frame(out, PAYLOAD);
    return 0;
}
