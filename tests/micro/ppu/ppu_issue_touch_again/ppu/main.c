/* PPU probe: what a second touch of a line that a first touch still
 * brings from memory does to a later load of the line. The second touch
 * comes after 0 to 8 touches that miss the L1 in the line's set, after
 * touches that hit, and before more touches in the set.
 *
 * Each loop runs a fixed body ITER times between two time-base reads,
 * REPS times, and records the smallest and the largest delta. The loop
 * branch is bdnz. r4 walks an 8 MB ring of one doubleword per 128-byte
 * line, each node holding the address of the next, in line order, so a
 * load reaches memory unless a touch brought its line in.
 *
 * The L1 picks a line's set from address bits 7 to 12, and a user page
 * is 64 KB or 1 MB, so the effective and the real address agree in those
 * bits.
 *
 * r20 holds a 64 KB-aligned 320 KB conflict buffer, laid out as in the
 * ppu_issue_touch_queue probe: S(n) touches n of its lines in the L1 set
 * of r4's line, and C(n) touches the n lines after those. Each line is
 * touched once in four visits to its set, so each touch misses the L1
 * and hits the L2.
 *
 * r21 holds an 8 KB-aligned 32 KB hit buffer: four lines in each L1 set,
 * 8 KB apart. L loads the four lines in r4's set, and waits for them, so
 * the four lines fill the set's four ways before the pass touches. Hk is
 * a touch of the hit buffer's line k in that set. r23, r24 and r25 hold
 * 8192, 16384 and 24576.
 *
 * r19 holds an 8 KB-aligned 64 KB revisit buffer, laid out as in the
 * ppu_issue_touch_reload probe: R touches its eight lines in the L1 set
 * of r4's line, the same eight at each visit to the set, so the L1 keeps
 * some of them from one visit to the next.
 *
 *   T    = dcbt 0,r4: the line the next load reads
 *   P    = rlwinm 10,4,0,19,24; rlwinm 11,4,3,14,15;
 *          add 10,10,11; add 10,10,20
 *   C(n) = n x (dcbt 0,r10; addi 10,10,8192)
 *   S(n) = P C(n)
 *   L    = rlwinm 22,4,0,19,24; add 22,22,21;
 *          ld 26,0(22); ld 27,8192(22); ld 28,16384(22); ld 29,24576(22);
 *          add 26,26,27; add 28,28,29
 *   H0   = dcbt 0,r22       H1 = dcbt r22,r23
 *   H2   = dcbt r22,r24     H3 = dcbt r22,r25
 *   R(k) = rlwinm 10,4,0,19,24; add 10,10,19; C(k), and R = R(8)
 *   V    = rlwinm 10,4,0,19,24; add 10,10,19; addis 10,10,1;
 *          8 x (addi 10,10,-8192; dcbt 0,r10): R in reverse order
 *
 *   loop   body
 *   0-8    T S(n) nop ld, n = 0 to 8
 *   9-17   T S(n) T ld, n = 0 to 8
 *   18     T S(2) T C(2) nop ld
 *   19     T S(3) T C(3) nop ld
 *   20     T S(5) T C(1) nop ld
 *   21-25  L T S(n) nop ld, n = 0, 3, 5, 6, 7
 *   26-30  L T S(n) T ld, n = 0, 3, 5, 6, 7
 *   31     L T H3 S(5) nop ld
 *   32     L T H3 S(5) T ld
 *   33     L T H3 S(6) nop ld
 *   34     L T H3 S(6) T ld
 *   35     L T H3 H2 H1 S(3) nop ld
 *   36     L T H3 H2 H1 S(3) T ld
 *   37     T R nop ld
 *   38     T R T ld
 *   39     R ld
 *   40     T nop ld, loop 0 again
 *   41     L T S(3) H0 nop ld
 *   42-45  L T S(3) Hk T ld, k = 0 to 3
 *   46     L T H0 S(3) nop ld
 *   47     L T H0 S(3) T ld
 *   48     L T S(3) H0 H1 H2 nop ld
 *   49     L T S(3) H0 H1 H2 T ld
 *   50     L T S(3) H0 H1 H2 H3 ld
 *   51-58  T R(k) nop ld and T R(k) T ld, k = 4 to 7
 *   59     T R(4) T C(4) nop ld
 *   60     T V nop ld
 *   61     T V T ld
 *   62     R(6) ld
 *
 * Loops 9 to 17 differ from loops 0 to 8 in one word, the second touch.
 * Loops 18 to 20 put touches of the set after the second touch. Loops 21
 * to 36 repeat loops 0 to 3, 5, 6 and 13 to 16 of the
 * ppu_issue_touch_hit_count probe, each beside its pair, and loops 37 to
 * 39 repeat loops 1 to 3 of the ppu_issue_touch_reload probe. The ring's
 * pointer carries over from run to run.
 *
 * After L, the set's tree points at H0's way, so T's reload takes it.
 * Loops 41 to 50 touch H0, the line T's reload will replace, or another
 * hit-buffer line, before or after S(3), and repeat loops 11, 12 and 17
 * of the ppu_issue_touch_hit_count probe. Loops 51 to 62 revisit fewer
 * lines, split R with the second touch, or touch the eight lines in
 * reverse order.
 *
 * Payload: big-endian u64 words. Loop i's smallest delta is word 2i and
 * its largest word 2i + 1.
 *   word
 *  126 the ring's final pointer (keeps each loop live)
 *  127 REPS
 *  128 log2 of ITER
 *  129 0x50505441 ("PPTA"): the probe wrote every word
 */

#include <sys/process.h>
#include <sys/tty.h>

#include "cgov_lv2.h"
#include "cgov_ppu.h"
#include "cgov_out.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define LOOPS     63
#define WORDS     (2 * LOOPS + 4)
#define PAYLOAD   (WORDS * 8)
#define REPS      9
#define ITER_LOG2 12

#define LINE           128
#define MEM_BYTES      (8u * 1024u * 1024u)
#define CONFLICT_BYTES (320u * 1024u)
#define HIT_BYTES      (32u * 1024u)
#define REVISIT_BYTES  (64u * 1024u)

static volatile unsigned char out[PAYLOAD] __attribute__((aligned(128)));

static unsigned char mem_ring[MEM_BYTES] __attribute__((aligned(128)));
static unsigned char conflict[CONFLICT_BYTES] __attribute__((aligned(65536)));
static unsigned char hit[HIT_BYTES] __attribute__((aligned(8192)));
static unsigned char revisit[REVISIT_BYTES] __attribute__((aligned(8192)));
static u64 mem_head;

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

/* Link `bytes` at `ring` into one cycle of one doubleword per line, in
 * line order. Returns the address of the first node. */
static u64 build_ring(unsigned char *ring, unsigned bytes)
{
    unsigned n = bytes / LINE;
    unsigned i;
    for (i = 0; i < n; i++) {
        u64 *node = (u64 *)(ring + i * LINE);
        *node = EA(ring + ((i + 1) % n) * LINE);
    }
    return EA(ring);
}

#define LOOP_BEGIN "mtctr %[n]\n" ".p2align 5\n" "1:\n"
#define LOOP_END   "bdnz 1b\n"

#define T        ".long 0x7c00222c\n"
#define DCBT_R10 ".long 0x7c00522c\n"
#define H0       ".long 0x7c00b22c\n"
#define H1       ".long 0x7c16ba2c\n"
#define H2       ".long 0x7c16c22c\n"
#define H3       ".long 0x7c16ca2c\n"
#define LD       "ld 4,0(4)\n"
#define NOP      "nop\n"
#define L                                                          \
    "rlwinm 22,4,0,19,24\n" "add 22,22,21\n"                       \
    "ld 26,0(22)\n" "ld 27,8192(22)\n"                             \
    "ld 28,16384(22)\n" "ld 29,24576(22)\n"                        \
    "add 26,26,27\n" "add 28,28,29\n"
#define PROLOGUE                                                   \
    "rlwinm 10,4,0,19,24\n" "rlwinm 11,4,3,14,15\n"                \
    "add 10,10,11\n" "add 10,10,20\n"
#define C1 DCBT_R10 "addi 10,10,8192\n"
#define C2 C1 C1
#define C3 C2 C1
#define C4 C2 C2
#define C5 C4 C1
#define C6 C4 C2
#define C7 C4 C3
#define C8 C4 C4
#define S0 PROLOGUE
#define S1 PROLOGUE C1
#define S2 PROLOGUE C2
#define S3 PROLOGUE C3
#define S4 PROLOGUE C4
#define S5 PROLOGUE C5
#define S6 PROLOGUE C6
#define S7 PROLOGUE C7
#define S8 PROLOGUE C8
#define RP "rlwinm 10,4,0,19,24\n" "add 10,10,19\n"
#define R  RP C8
#define V1 "addi 10,10,-8192\n" DCBT_R10
#define V  RP "addis 10,10,1\n" V1 V1 V1 V1 V1 V1 V1 V1
#define EARLY3 H3 H2 H1

#define CHASE(name, body)                                          \
    static u64 __attribute__((noinline)) name(u64 n)               \
    {                                                              \
        register u64 p __asm__("4") = mem_head;                    \
        register u64 v __asm__("19") = EA(revisit);                \
        register u64 c __asm__("20") = EA(conflict);               \
        register u64 h __asm__("21") = EA(hit);                    \
        register u64 o1 __asm__("23") = 8192;                      \
        register u64 o2 __asm__("24") = 16384;                     \
        register u64 o3 __asm__("25") = 24576;                     \
        u64 t0 = timebase();                                       \
        __asm__ volatile (                                         \
            LOOP_BEGIN body LOOP_END                               \
            : "+r"(p)                                              \
            : [n] "r"(n), "r"(v), "r"(c), "r"(h), "r"(o1), "r"(o2), \
              "r"(o3)                                              \
            : "r10", "r11", "r22", "r26", "r27", "r28", "r29",     \
              "ctr", "memory");                                    \
        mem_head = p;                                              \
        return timebase() - t0;                                    \
    }

CHASE(loop_t_s0, T S0 NOP LD)
CHASE(loop_t_s1, T S1 NOP LD)
CHASE(loop_t_s2, T S2 NOP LD)
CHASE(loop_t_s3, T S3 NOP LD)
CHASE(loop_t_s4, T S4 NOP LD)
CHASE(loop_t_s5, T S5 NOP LD)
CHASE(loop_t_s6, T S6 NOP LD)
CHASE(loop_t_s7, T S7 NOP LD)
CHASE(loop_t_s8, T S8 NOP LD)
CHASE(loop_t_s0_t, T S0 T LD)
CHASE(loop_t_s1_t, T S1 T LD)
CHASE(loop_t_s2_t, T S2 T LD)
CHASE(loop_t_s3_t, T S3 T LD)
CHASE(loop_t_s4_t, T S4 T LD)
CHASE(loop_t_s5_t, T S5 T LD)
CHASE(loop_t_s6_t, T S6 T LD)
CHASE(loop_t_s7_t, T S7 T LD)
CHASE(loop_t_s8_t, T S8 T LD)
CHASE(loop_t_s2_t_c2, T S2 T C2 NOP LD)
CHASE(loop_t_s3_t_c3, T S3 T C3 NOP LD)
CHASE(loop_t_s5_t_c1, T S5 T C1 NOP LD)
CHASE(loop_l_t_s0, L T S0 NOP LD)
CHASE(loop_l_t_s3, L T S3 NOP LD)
CHASE(loop_l_t_s5, L T S5 NOP LD)
CHASE(loop_l_t_s6, L T S6 NOP LD)
CHASE(loop_l_t_s7, L T S7 NOP LD)
CHASE(loop_l_t_s0_t, L T S0 T LD)
CHASE(loop_l_t_s3_t, L T S3 T LD)
CHASE(loop_l_t_s5_t, L T S5 T LD)
CHASE(loop_l_t_s6_t, L T S6 T LD)
CHASE(loop_l_t_s7_t, L T S7 T LD)
CHASE(loop_l_t_h1_s5, L T H3 S5 NOP LD)
CHASE(loop_l_t_h1_s5_t, L T H3 S5 T LD)
CHASE(loop_l_t_h1_s6, L T H3 S6 NOP LD)
CHASE(loop_l_t_h1_s6_t, L T H3 S6 T LD)
CHASE(loop_l_t_h3_s3, L T EARLY3 S3 NOP LD)
CHASE(loop_l_t_h3_s3_t, L T EARLY3 S3 T LD)
CHASE(loop_t_r, T R NOP LD)
CHASE(loop_t_r_t, T R T LD)
CHASE(loop_r, R LD)
CHASE(loop_l_t_s3_h0, L T S3 H0 NOP LD)
CHASE(loop_l_t_s3_h0_t, L T S3 H0 T LD)
CHASE(loop_l_t_s3_h1_t, L T S3 H1 T LD)
CHASE(loop_l_t_s3_h2_t, L T S3 H2 T LD)
CHASE(loop_l_t_s3_h3_t, L T S3 H3 T LD)
CHASE(loop_l_t_h0_s3, L T H0 S3 NOP LD)
CHASE(loop_l_t_h0_s3_t, L T H0 S3 T LD)
CHASE(loop_l_t_s3_late3, L T S3 H0 H1 H2 NOP LD)
CHASE(loop_l_t_s3_late3_t, L T S3 H0 H1 H2 T LD)
CHASE(loop_l_t_s3_late4, L T S3 H0 H1 H2 H3 LD)
CHASE(loop_t_r4, T RP C4 NOP LD)
CHASE(loop_t_r4_t, T RP C4 T LD)
CHASE(loop_t_r5, T RP C5 NOP LD)
CHASE(loop_t_r5_t, T RP C5 T LD)
CHASE(loop_t_r6, T RP C6 NOP LD)
CHASE(loop_t_r6_t, T RP C6 T LD)
CHASE(loop_t_r7, T RP C7 NOP LD)
CHASE(loop_t_r7_t, T RP C7 T LD)
CHASE(loop_t_r4_t_c4, T RP C4 T C4 NOP LD)
CHASE(loop_t_v, T V NOP LD)
CHASE(loop_t_v_t, T V T LD)
CHASE(loop_r6, RP C6 LD)

int main(void)
{
    unsigned i;
    const u64 n = 1ull << ITER_LOG2;

    for (i = 0; i < PAYLOAD; i++)
        out[i] = 0;
    mem_head = build_ring(mem_ring, MEM_BYTES);

    TIMED(0, loop_t_s0(n));
    TIMED(1, loop_t_s1(n));
    TIMED(2, loop_t_s2(n));
    TIMED(3, loop_t_s3(n));
    TIMED(4, loop_t_s4(n));
    TIMED(5, loop_t_s5(n));
    TIMED(6, loop_t_s6(n));
    TIMED(7, loop_t_s7(n));
    TIMED(8, loop_t_s8(n));
    TIMED(9, loop_t_s0_t(n));
    TIMED(10, loop_t_s1_t(n));
    TIMED(11, loop_t_s2_t(n));
    TIMED(12, loop_t_s3_t(n));
    TIMED(13, loop_t_s4_t(n));
    TIMED(14, loop_t_s5_t(n));
    TIMED(15, loop_t_s6_t(n));
    TIMED(16, loop_t_s7_t(n));
    TIMED(17, loop_t_s8_t(n));
    TIMED(18, loop_t_s2_t_c2(n));
    TIMED(19, loop_t_s3_t_c3(n));
    TIMED(20, loop_t_s5_t_c1(n));
    TIMED(21, loop_l_t_s0(n));
    TIMED(22, loop_l_t_s3(n));
    TIMED(23, loop_l_t_s5(n));
    TIMED(24, loop_l_t_s6(n));
    TIMED(25, loop_l_t_s7(n));
    TIMED(26, loop_l_t_s0_t(n));
    TIMED(27, loop_l_t_s3_t(n));
    TIMED(28, loop_l_t_s5_t(n));
    TIMED(29, loop_l_t_s6_t(n));
    TIMED(30, loop_l_t_s7_t(n));
    TIMED(31, loop_l_t_h1_s5(n));
    TIMED(32, loop_l_t_h1_s5_t(n));
    TIMED(33, loop_l_t_h1_s6(n));
    TIMED(34, loop_l_t_h1_s6_t(n));
    TIMED(35, loop_l_t_h3_s3(n));
    TIMED(36, loop_l_t_h3_s3_t(n));
    TIMED(37, loop_t_r(n));
    TIMED(38, loop_t_r_t(n));
    TIMED(39, loop_r(n));
    TIMED(40, loop_t_s0(n));
    TIMED(41, loop_l_t_s3_h0(n));
    TIMED(42, loop_l_t_s3_h0_t(n));
    TIMED(43, loop_l_t_s3_h1_t(n));
    TIMED(44, loop_l_t_s3_h2_t(n));
    TIMED(45, loop_l_t_s3_h3_t(n));
    TIMED(46, loop_l_t_h0_s3(n));
    TIMED(47, loop_l_t_h0_s3_t(n));
    TIMED(48, loop_l_t_s3_late3(n));
    TIMED(49, loop_l_t_s3_late3_t(n));
    TIMED(50, loop_l_t_s3_late4(n));
    TIMED(51, loop_t_r4(n));
    TIMED(52, loop_t_r4_t(n));
    TIMED(53, loop_t_r5(n));
    TIMED(54, loop_t_r5_t(n));
    TIMED(55, loop_t_r6(n));
    TIMED(56, loop_t_r6_t(n));
    TIMED(57, loop_t_r7(n));
    TIMED(58, loop_t_r7_t(n));
    TIMED(59, loop_t_r4_t_c4(n));
    TIMED(60, loop_t_v(n));
    TIMED(61, loop_t_v_t(n));
    TIMED(62, loop_r6(n));

    put(2 * LOOPS, mem_head);
    put(2 * LOOPS + 1, REPS);
    put(2 * LOOPS + 2, ITER_LOG2);
    put(2 * LOOPS + 3, 0x50505441ull);

    cgov_write_frame(out, PAYLOAD);
    return 0;
}
