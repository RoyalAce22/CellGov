/* PPU probe: what a load right after a memory touch waits for. Each loop
 * runs a fixed body ITER times between two time-base reads, REPS times,
 * and records the smallest and the largest delta. The loop branch is
 * bdnz.
 *
 * The L1 picks a line's set from address bits 7 to 12 and the L2 from
 * bits 7 to 15. A user page is 64 KB or 1 MB, so the effective and the
 * real address agree in those bits. Every buffer is 64 KB aligned.
 *
 *   H       one line of the 264 KB buffer A, in L1 set 37. Every pass
 *           loads it, and no other line here uses set 37 of either
 *           cache, so each load of H hits the L1.
 *   Q       32 lines of A, 8 KB apart, in L1 set 5. A load of the next
 *           one misses the L1 and hits the L2.
 *   L       32 lines of A, 8 KB apart, in L1 set 9. A touch of the next
 *           one misses the L1 and hits the L2.
 *   O       lines of a 4 MB buffer 256 bytes apart: even sets of both
 *           caches, which H, Q and L do not use. Each touch reaches
 *           memory.
 *   S       lines of an 8 MB buffer 64 KB apart, in L1 set 37 and an L2
 *           set no other line here uses. Each touch reaches memory.
 *
 * r12 is the chain: r10 holds A + 640, each line holds zero, and each
 * load is followed by `add 12,10,11`, so r12 stays A + 640 and the next
 * load's address waits for the one before.
 *
 *   P     = ld 11,4096(12); add 12,10,11                    H
 *   Q     = ldx 11,12,14; add 12,10,11;
 *           addi 14,14,8192; rlwinm 14,14,0,14,31           Q
 *   TO    = dcbt 28,27; addi 27,27,256; rlwinm 27,27,0,10,31
 *   TN    = TO with nop for the dcbt
 *   TL    = dcbt 12,29; addi 29,29,8192; rlwinm 29,29,0,14,31
 *   TS    = dcbt 24,25; addis 25,25,1; rlwinm 25,25,0,9,31
 *   I(n)  = n x addi 9,8,1                                  (independent)
 *   OD8   = 8 x (dcbt 28,27; addi 27,27,256); rlwinm 27,27,0,10,31
 *   ON8   = OD8 with nop for each dcbt
 *   OI8   = add 26,28,27; dcbt 26,16 ... dcbt 26,23;
 *           addi 27,27,2048; rlwinm 27,27,0,10,31
 *           (r16 to r23 hold 0, 256, ..., 1792: eight touches with no
 *           addi between one touch's address and the next)
 *   OI8N  = OI8 with nop for each dcbt
 *   W(k)  = k x mulld 12,12,15                              (r15 = 1)
 *
 *   loop
 *   0   P TN P W(40)
 *   1   P TO P W(40)
 *   2   P TO I(1) P W(40)
 *   3   P TO I(2) P W(40)
 *   4   P TO I(4) P W(40)
 *   5   P TO I(8) P W(40)
 *   6   P TN Q W(40)
 *   7   P TO Q W(40)
 *   8   P TN W(40)
 *   9   P TO W(40)
 *   10  P TL P W(40)
 *   11  P ON8 P W(80)
 *   12  P OD8 P W(80)
 *   13  P OI8N P W(80)
 *   14  P OI8 P W(80)
 *   15  P TS P W(40)
 *
 * Loops 1 to 5 load H after a touch of a memory line in another set,
 * with 0 to 8 independent instructions between; loop 0 is the same with
 * no touch. Loops 6 and 7 load a line of the L2 instead. Loops 8 and 9
 * have no load after the touch: the multiply chain follows it. Loop 10
 * touches a line of the L2, and loop 15 a memory line in H's set. Loops
 * 11 to 14 send eight touches, with and without an addi between each
 * touch's address and the next. W(k) lets the touches go before the next
 * pass.
 *
 * The offsets carry over from run to run.
 *
 * Payload: big-endian u64 words. Loop i's smallest delta is word 2i and
 * its largest word 2i + 1.
 *   word
 *  32  the low 16 bits of the three buffers' addresses, ORed (0)
 *  33  REPS
 *  34  log2 of ITER
 *  35  0x5050544c ("PPTL"): the probe wrote every word
 */

#include <sys/process.h>
#include <sys/tty.h>

#include "cgov_lv2.h"
#include "cgov_ppu.h"
#include "cgov_out.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define LOOPS     16
#define WORDS     (2 * LOOPS + 4)
#define PAYLOAD   (WORDS * 8)
#define REPS      5
#define ITER_LOG2 12

#define A_BYTES   (264u * 1024u)
#define S_OFF     (32u * 1024u + 37u * 128u)
#define S_BYTES   (8u * 1024u * 1024u + 64u * 1024u)
#define O_BYTES   (4u * 1024u * 1024u + 64u * 1024u)

static volatile unsigned char out[PAYLOAD] __attribute__((aligned(128)));

static unsigned char a_buf[A_BYTES] __attribute__((aligned(65536)));
static unsigned char s_buf[S_BYTES] __attribute__((aligned(65536)));
static unsigned char o_buf[O_BYTES] __attribute__((aligned(65536)));
static u64 q_off;
static u64 l_off = 512;
static u64 s_off;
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

#define P  "ld 11,4096(12)\n" "add 12,10,11\n"
#define Q  "ldx 11,12,14\n" "add 12,10,11\n" \
           "addi 14,14,8192\n" "rlwinm 14,14,0,14,31\n"
/* dcbt r28,r27 */
#define TO ".long 0x7c1cda2c\n" "addi 27,27,256\n" "rlwinm 27,27,0,10,31\n"
#define TN "nop\n" "addi 27,27,256\n" "rlwinm 27,27,0,10,31\n"
/* dcbt r12,r29 */
#define TL ".long 0x7c0cea2c\n" "addi 29,29,8192\n" "rlwinm 29,29,0,14,31\n"
/* dcbt r24,r25 */
#define TS ".long 0x7c18ca2c\n" "addis 25,25,1\n" "rlwinm 25,25,0,9,31\n"
#define I(n) ".rept " #n "\n" "addi 9,8,1\n" ".endr\n"
#define OD8                                                        \
    ".rept 8\n" ".long 0x7c1cda2c\n" "addi 27,27,256\n" ".endr\n"  \
    "rlwinm 27,27,0,10,31\n"
#define ON8                                                        \
    ".rept 8\n" "nop\n" "addi 27,27,256\n" ".endr\n"               \
    "rlwinm 27,27,0,10,31\n"
/* dcbt r26,r16 .. dcbt r26,r23 */
#define OI8                                                        \
    "add 26,28,27\n"                                               \
    ".long 0x7c1a822c\n" ".long 0x7c1a8a2c\n"                      \
    ".long 0x7c1a922c\n" ".long 0x7c1a9a2c\n"                      \
    ".long 0x7c1aa22c\n" ".long 0x7c1aaa2c\n"                      \
    ".long 0x7c1ab22c\n" ".long 0x7c1aba2c\n"                      \
    "addi 27,27,2048\n" "rlwinm 27,27,0,10,31\n"
#define OI8N                                                       \
    "add 26,28,27\n"                                               \
    ".rept 8\n" "nop\n" ".endr\n"                                  \
    "addi 27,27,2048\n" "rlwinm 27,27,0,10,31\n"
#define W(k) ".rept " #k "\n" "mulld 12,12,15\n" ".endr\n"

#define PROBE(name, body)                                          \
    static u64 __attribute__((noinline)) name(u64 n)               \
    {                                                              \
        register u64 any __asm__("8") = 0;                         \
        register u64 base __asm__("10") = EA(a_buf) + 640;         \
        register u64 p __asm__("12") = EA(a_buf) + 640;            \
        register u64 qo __asm__("14") = q_off;                     \
        register u64 one __asm__("15") = 1;                        \
        register u64 k0 __asm__("16") = 0;                         \
        register u64 k1 __asm__("17") = 256;                       \
        register u64 k2 __asm__("18") = 512;                       \
        register u64 k3 __asm__("19") = 768;                       \
        register u64 k4 __asm__("20") = 1024;                      \
        register u64 k5 __asm__("21") = 1280;                      \
        register u64 k6 __asm__("22") = 1536;                      \
        register u64 k7 __asm__("23") = 1792;                      \
        register u64 sb __asm__("24") = EA(s_buf) + S_OFF;         \
        register u64 so __asm__("25") = s_off;                     \
        register u64 oo __asm__("27") = o_off;                     \
        register u64 ob __asm__("28") = EA(o_buf);                 \
        register u64 lo __asm__("29") = l_off;                     \
        u64 t0 = timebase();                                       \
        __asm__ volatile (                                         \
            LOOP_BEGIN body LOOP_END                               \
            : "+r"(p), "+r"(qo), "+r"(so), "+r"(oo), "+r"(lo)      \
            : [n] "r"(n), "r"(any), "r"(base), "r"(one), "r"(k0),  \
              "r"(k1), "r"(k2), "r"(k3), "r"(k4), "r"(k5),         \
              "r"(k6), "r"(k7), "r"(sb), "r"(ob)                   \
            : "r9", "r11", "r26", "ctr", "memory");                \
        q_off = qo;                                                \
        s_off = so;                                                \
        o_off = oo;                                                \
        l_off = lo;                                                \
        return timebase() - t0;                                    \
    }

PROBE(loop_none,   P TN P W(40))
PROBE(loop_i0,     P TO P W(40))
PROBE(loop_i1,     P TO I(1) P W(40))
PROBE(loop_i2,     P TO I(2) P W(40))
PROBE(loop_i4,     P TO I(4) P W(40))
PROBE(loop_i8,     P TO I(8) P W(40))
PROBE(loop_q_none, P TN Q W(40))
PROBE(loop_q,      P TO Q W(40))
PROBE(loop_w_none, P TN W(40))
PROBE(loop_w,      P TO W(40))
PROBE(loop_l2,     P TL P W(40))
PROBE(loop_on8,    P ON8 P W(80))
PROBE(loop_od8,    P OD8 P W(80))
PROBE(loop_oi8n,   P OI8N P W(80))
PROBE(loop_oi8,    P OI8 P W(80))
PROBE(loop_set,    P TS P W(40))

int main(void)
{
    unsigned i;
    const u64 n = 1ull << ITER_LOG2;

    for (i = 0; i < PAYLOAD; i++)
        out[i] = 0;

    TIMED(0, loop_none(n));
    TIMED(1, loop_i0(n));
    TIMED(2, loop_i1(n));
    TIMED(3, loop_i2(n));
    TIMED(4, loop_i4(n));
    TIMED(5, loop_i8(n));
    TIMED(6, loop_q_none(n));
    TIMED(7, loop_q(n));
    TIMED(8, loop_w_none(n));
    TIMED(9, loop_w(n));
    TIMED(10, loop_l2(n));
    TIMED(11, loop_on8(n));
    TIMED(12, loop_od8(n));
    TIMED(13, loop_oi8n(n));
    TIMED(14, loop_oi8(n));
    TIMED(15, loop_set(n));

    put(2 * LOOPS, (EA(a_buf) | EA(s_buf) | EA(o_buf)) & 0xFFFFull);
    put(2 * LOOPS + 1, REPS);
    put(2 * LOOPS + 2, ITER_LOG2);
    put(2 * LOOPS + 3, 0x5050544cull);

    cgov_write_frame(out, PAYLOAD);
    return 0;
}
