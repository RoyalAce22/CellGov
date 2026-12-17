/* PPU probe: how many of the eight revisited lines of an L1 set miss on
 * each visit, after a touch of a line that the next load reads from
 * memory, and which of them the set holds when the pass ends.
 *
 * Each loop runs a fixed body ITER times between two time-base reads,
 * REPS times, and records the smallest and the largest delta. The loop
 * branch is bdnz. r4 walks an 8 MB ring of one doubleword per 128-byte
 * line, each node holding the address of the next, in line order, so a
 * load reaches memory unless a touch brought its line in. Each pass
 * visits the next L1 set, so a set is visited once in 64 passes.
 *
 * The L1 picks a line's set from address bits 7 to 12, and a user page
 * is 64 KB or 1 MB, so the effective and the real address agree in those
 * bits.
 *
 * r19 holds an 8 KB-aligned 64 KB revisit buffer, laid out as in the
 * ppu_issue_touch_reload probe: R(k) touches its first k lines in the L1
 * set of r4's line, the same k at each visit to the set, and R is R(8).
 *
 * r20 holds a 64 KB-aligned 320 KB conflict buffer, laid out as in the
 * ppu_issue_touch_queue probe: S(n) touches n of its lines in the L1 set
 * of r4's line. Each line is touched once in four visits to its set, so
 * each touch misses the L1 and hits the L2.
 *
 * Q saves r4 in r14 and the revisit buffer's line 4 in r4's set in r12.
 * After the load, Pj loads revisit line j of that set, and PC loads the
 * line the load just read. Each waits for the load, and the next pass
 * waits for it, so a line that the set holds costs less than one that
 * it does not.
 *
 *   T    = dcbt 0,r4: the line the next load reads
 *   C(n) = n x (dcbt 0,r10; addi 10,10,8192)
 *   S(n) = rlwinm 10,4,0,19,24; rlwinm 11,4,3,14,15;
 *          add 10,10,11; add 10,10,20; C(n)
 *   R(k) = rlwinm 10,4,0,19,24; add 10,10,19; C(k), and R = R(8)
 *   Q    = mr 14,4; rlwinm 12,4,0,19,24; add 12,12,19;
 *          addi 12,12,16384; addi 12,12,16384
 *   Pj   = xor 5,4,4; add 5,5,12; ld 5,(j - 4) x 8192(5);
 *          xor 5,5,5; add 4,4,5
 *   PC   = xor 5,4,4; add 5,5,14; ld 5,8(5); xor 5,5,5; add 4,4,5
 *
 *   loop   body
 *   0      T nop ld
 *   1-20   T R(k) T S(n) nop ld, k = 4 to 7, n = 0 to 4, k first
 *   21-22  T R T S(n) nop ld, n = 1 and 2
 *   23-30  Q T R nop ld Pj, j = 0 to 7
 *   31-38  Q T R T ld Pj, j = 0 to 7
 *   39     Q T R nop ld PC
 *   40     Q T R T ld PC
 *   41     Q T R nop ld
 *   42     Q T R T ld
 *   43-45  R(k) ld, k = 4, 5 and 7
 *   46     T R nop ld
 *   47     T R T ld
 *
 * Loops 1 to 22 ask how many touches of the conflict buffer after the
 * second touch free the load after R(k): the ppu_issue_touch_again
 * capture frees it after R and not after R(4) to R(7). Loops 23 to 40
 * ask which lines the set holds when the pass ends, and loops 41 and 42
 * time the same passes without the read. Loops 46 and 47 repeat loops 37
 * and 38 of the ppu_issue_touch_again probe. The ring's pointer carries
 * over from run to run.
 *
 * Payload: big-endian u64 words. Loop i's smallest delta is word 2i and
 * its largest word 2i + 1.
 *   word
 *   96 the ring's final pointer (keeps each loop live)
 *   97 REPS
 *   98 log2 of ITER
 *   99 0x5052564c ("PRVL"): the probe wrote every word
 */

#include <sys/process.h>
#include <sys/tty.h>

#include "cgov_lv2.h"
#include "cgov_ppu.h"
#include "cgov_out.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define LOOPS     48
#define WORDS     (2 * LOOPS + 4)
#define PAYLOAD   (WORDS * 8)
#define REPS      9
#define ITER_LOG2 12

#define LINE           128
#define MEM_BYTES      (8u * 1024u * 1024u)
#define CONFLICT_BYTES (320u * 1024u)
#define REVISIT_BYTES  (64u * 1024u)

static volatile unsigned char out[PAYLOAD] __attribute__((aligned(128)));

static unsigned char mem_ring[MEM_BYTES] __attribute__((aligned(128)));
static unsigned char conflict[CONFLICT_BYTES] __attribute__((aligned(65536)));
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
#define LD       "ld 4,0(4)\n"
#define NOP      "nop\n"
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
#define RP "rlwinm 10,4,0,19,24\n" "add 10,10,19\n"
#define R  RP C8
#define Q                                                          \
    "mr 14,4\n" "rlwinm 12,4,0,19,24\n" "add 12,12,19\n"           \
    "addi 12,12,16384\n" "addi 12,12,16384\n"
#define USE5 "xor 5,5,5\n" "add 4,4,5\n"
#define P(off) "xor 5,4,4\n" "add 5,5,12\n" "ld 5," #off "(5)\n" USE5
#define P0 P(-32768)
#define P1 P(-24576)
#define P2 P(-16384)
#define P3 P(-8192)
#define P4 P(0)
#define P5 P(8192)
#define P6 P(16384)
#define P7 P(24576)
#define PC "xor 5,4,4\n" "add 5,5,14\n" "ld 5,8(5)\n" USE5

#define CHASE(name, body)                                          \
    static u64 __attribute__((noinline)) name(u64 n)               \
    {                                                              \
        register u64 p __asm__("4") = mem_head;                    \
        register u64 v __asm__("19") = EA(revisit);                \
        register u64 c __asm__("20") = EA(conflict);               \
        u64 t0 = timebase();                                       \
        __asm__ volatile (                                         \
            LOOP_BEGIN body LOOP_END                               \
            : "+r"(p)                                              \
            : [n] "r"(n), "r"(v), "r"(c)                           \
            : "r5", "r10", "r11", "r12", "r14", "ctr", "memory");  \
        mem_head = p;                                              \
        return timebase() - t0;                                    \
    }

CHASE(loop_t, T NOP LD)
CHASE(loop_r4_s0, T RP C4 T S0 NOP LD)
CHASE(loop_r4_s1, T RP C4 T S1 NOP LD)
CHASE(loop_r4_s2, T RP C4 T S2 NOP LD)
CHASE(loop_r4_s3, T RP C4 T S3 NOP LD)
CHASE(loop_r4_s4, T RP C4 T S4 NOP LD)
CHASE(loop_r5_s0, T RP C5 T S0 NOP LD)
CHASE(loop_r5_s1, T RP C5 T S1 NOP LD)
CHASE(loop_r5_s2, T RP C5 T S2 NOP LD)
CHASE(loop_r5_s3, T RP C5 T S3 NOP LD)
CHASE(loop_r5_s4, T RP C5 T S4 NOP LD)
CHASE(loop_r6_s0, T RP C6 T S0 NOP LD)
CHASE(loop_r6_s1, T RP C6 T S1 NOP LD)
CHASE(loop_r6_s2, T RP C6 T S2 NOP LD)
CHASE(loop_r6_s3, T RP C6 T S3 NOP LD)
CHASE(loop_r6_s4, T RP C6 T S4 NOP LD)
CHASE(loop_r7_s0, T RP C7 T S0 NOP LD)
CHASE(loop_r7_s1, T RP C7 T S1 NOP LD)
CHASE(loop_r7_s2, T RP C7 T S2 NOP LD)
CHASE(loop_r7_s3, T RP C7 T S3 NOP LD)
CHASE(loop_r7_s4, T RP C7 T S4 NOP LD)
CHASE(loop_r8_s1, T R T S1 NOP LD)
CHASE(loop_r8_s2, T R T S2 NOP LD)
CHASE(loop_p0, Q T R NOP LD P0)
CHASE(loop_p1, Q T R NOP LD P1)
CHASE(loop_p2, Q T R NOP LD P2)
CHASE(loop_p3, Q T R NOP LD P3)
CHASE(loop_p4, Q T R NOP LD P4)
CHASE(loop_p5, Q T R NOP LD P5)
CHASE(loop_p6, Q T R NOP LD P6)
CHASE(loop_p7, Q T R NOP LD P7)
CHASE(loop_p0_t, Q T R T LD P0)
CHASE(loop_p1_t, Q T R T LD P1)
CHASE(loop_p2_t, Q T R T LD P2)
CHASE(loop_p3_t, Q T R T LD P3)
CHASE(loop_p4_t, Q T R T LD P4)
CHASE(loop_p5_t, Q T R T LD P5)
CHASE(loop_p6_t, Q T R T LD P6)
CHASE(loop_p7_t, Q T R T LD P7)
CHASE(loop_pc, Q T R NOP LD PC)
CHASE(loop_pc_t, Q T R T LD PC)
CHASE(loop_q, Q T R NOP LD)
CHASE(loop_q_t, Q T R T LD)
CHASE(loop_only_r4, RP C4 LD)
CHASE(loop_only_r5, RP C5 LD)
CHASE(loop_only_r7, RP C7 LD)
CHASE(loop_t_r, T R NOP LD)
CHASE(loop_t_r_t, T R T LD)

int main(void)
{
    unsigned i;
    const u64 n = 1ull << ITER_LOG2;

    for (i = 0; i < PAYLOAD; i++)
        out[i] = 0;
    mem_head = build_ring(mem_ring, MEM_BYTES);

    TIMED(0, loop_t(n));
    TIMED(1, loop_r4_s0(n));
    TIMED(2, loop_r4_s1(n));
    TIMED(3, loop_r4_s2(n));
    TIMED(4, loop_r4_s3(n));
    TIMED(5, loop_r4_s4(n));
    TIMED(6, loop_r5_s0(n));
    TIMED(7, loop_r5_s1(n));
    TIMED(8, loop_r5_s2(n));
    TIMED(9, loop_r5_s3(n));
    TIMED(10, loop_r5_s4(n));
    TIMED(11, loop_r6_s0(n));
    TIMED(12, loop_r6_s1(n));
    TIMED(13, loop_r6_s2(n));
    TIMED(14, loop_r6_s3(n));
    TIMED(15, loop_r6_s4(n));
    TIMED(16, loop_r7_s0(n));
    TIMED(17, loop_r7_s1(n));
    TIMED(18, loop_r7_s2(n));
    TIMED(19, loop_r7_s3(n));
    TIMED(20, loop_r7_s4(n));
    TIMED(21, loop_r8_s1(n));
    TIMED(22, loop_r8_s2(n));
    TIMED(23, loop_p0(n));
    TIMED(24, loop_p1(n));
    TIMED(25, loop_p2(n));
    TIMED(26, loop_p3(n));
    TIMED(27, loop_p4(n));
    TIMED(28, loop_p5(n));
    TIMED(29, loop_p6(n));
    TIMED(30, loop_p7(n));
    TIMED(31, loop_p0_t(n));
    TIMED(32, loop_p1_t(n));
    TIMED(33, loop_p2_t(n));
    TIMED(34, loop_p3_t(n));
    TIMED(35, loop_p4_t(n));
    TIMED(36, loop_p5_t(n));
    TIMED(37, loop_p6_t(n));
    TIMED(38, loop_p7_t(n));
    TIMED(39, loop_pc(n));
    TIMED(40, loop_pc_t(n));
    TIMED(41, loop_q(n));
    TIMED(42, loop_q_t(n));
    TIMED(43, loop_only_r4(n));
    TIMED(44, loop_only_r5(n));
    TIMED(45, loop_only_r7(n));
    TIMED(46, loop_t_r(n));
    TIMED(47, loop_t_r_t(n));

    put(2 * LOOPS, mem_head);
    put(2 * LOOPS + 1, REPS);
    put(2 * LOOPS + 2, ITER_LOG2);
    put(2 * LOOPS + 3, 0x5052564cull);

    cgov_write_frame(out, PAYLOAD);
    return 0;
}
