/* PPU probe: whether a touch that finds its line in the L1 counts toward
 * the 8 touches of an L1 set at which a load of a touched line stops
 * waiting for the set's later touch reloads. The ppu_issue_touch_queue
 * capture counts touches that miss the L1. This probe adds touches that
 * hit: on lines no pending reload has taken, early in the pass, and on
 * lines that pending reloads have taken, late in the pass.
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
 * of r4's line. Each line is touched once in four visits to its set, so
 * each touch misses the L1 and hits the L2.
 *
 * r21 holds an 8 KB-aligned 32 KB hit buffer: four lines in each L1 set,
 * 8 KB apart. L loads the four lines in r4's set, and waits for them, so
 * the four lines fill the set's four ways before the pass touches. Hk is
 * a touch of the hit buffer's line k in that set. r23, r24 and r25 hold
 * 8192, 16384 and 24576.
 *
 *   T    = dcbt 0,r4: the line the next load reads
 *   P    = rlwinm 10,4,0,19,24; rlwinm 11,4,3,14,15;
 *          add 10,10,11; add 10,10,20
 *   S(n) = P; n x (dcbt 0,r10; addi 10,10,8192)
 *   L    = rlwinm 22,4,0,19,24; add 22,22,21;
 *          ld 26,0(22); ld 27,8192(22); ld 28,16384(22); ld 29,24576(22);
 *          add 26,26,27; add 28,28,29
 *   H0   = dcbt 0,r22      H1 = dcbt r22,r23
 *   H2   = dcbt r22,r24    H3 = dcbt r22,r25
 *
 *   loop  body                                 touches  hits
 *   0     L T nop ld                           1        0
 *   1     L T S(3) nop ld                      4        0
 *   2     L T S(6) nop ld                      7        0
 *   3     L T S(7) nop ld                      8        0
 *   4     L S(3) nop ld                        3        0
 *   5     L T H3 S(6) nop ld                   8        1 early
 *   6     L T H3 H2 H1 S(3) nop ld             7        3 early
 *   7     L T H3 H2 H1 S(4) nop ld             8        3 early
 *   8     L T H3 H2 H1 nop ld                  4        3 early
 *   9     L T H3 H2 H1 H3 H2 H1 H3 ld          8        7 early, 3 lines
 *   10    L T S(1) H3 H3 H3 H3 H3 H3 ld        8        6, 1 line
 *   11    L T S(3) H0 H1 H2 H3 ld              8        4 late
 *   12    L T S(3) H0 H1 H2 nop ld             7        3 late
 *   13    L T S(3) T ld                        5        0
 *   14    L T S(6) T ld                        8        0
 *   15    L T H3 S(5) T ld                     8        1 early
 *   16    L T H3 H2 H1 S(3) T ld               8        3 early
 *   17    L T S(3) H0 H1 H2 T ld               8        3 late
 *
 * After L, T's reload takes one of the four ways, so H1 to H3 stay; S(1)
 * takes one more, and H3, touched last, stays. After T and S(3), each of
 * the four ways is taken by a pending reload. Loops 13 to 17 end with a
 * second touch of the load's line, which the ppu_issue_touch_queue
 * capture counts as one more touch.
 *
 * The ring's pointer carries over from run to run.
 *
 * Payload: big-endian u64 words. Loop i's smallest delta is word 2i and
 * its largest word 2i + 1.
 *   word
 *  36  the ring's final pointer (keeps each loop live)
 *  37  REPS
 *  38  log2 of ITER
 *  39  0x50505448 ("PPTH"): the probe wrote every word
 */

#include <sys/process.h>
#include <sys/tty.h>

#include "cgov_lv2.h"
#include "cgov_ppu.h"
#include "cgov_out.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define LOOPS     18
#define WORDS     (2 * LOOPS + 4)
#define PAYLOAD   (WORDS * 8)
#define REPS      5
#define ITER_LOG2 12

#define LINE           128
#define MEM_BYTES      (8u * 1024u * 1024u)
#define CONFLICT_BYTES (320u * 1024u)
#define HIT_BYTES      (32u * 1024u)

static volatile unsigned char out[PAYLOAD] __attribute__((aligned(128)));

static unsigned char mem_ring[MEM_BYTES] __attribute__((aligned(128)));
static unsigned char conflict[CONFLICT_BYTES] __attribute__((aligned(65536)));
static unsigned char hit[HIT_BYTES] __attribute__((aligned(8192)));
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
#define SAME     DCBT_R10 "addi 10,10,8192\n"
#define SAME2    SAME SAME
#define SAME4    SAME2 SAME2

#define S1  PROLOGUE SAME
#define S3  PROLOGUE SAME2 SAME
#define S4  PROLOGUE SAME4
#define S5  PROLOGUE SAME4 SAME
#define S6  PROLOGUE SAME4 SAME2
#define S7  PROLOGUE SAME4 SAME2 SAME
#define EARLY3 H3 H2 H1

#define CHASE(name, body)                                          \
    static u64 __attribute__((noinline)) name(u64 n)               \
    {                                                              \
        register u64 p __asm__("4") = mem_head;                    \
        register u64 c __asm__("20") = EA(conflict);               \
        register u64 h __asm__("21") = EA(hit);                    \
        register u64 o1 __asm__("23") = 8192;                      \
        register u64 o2 __asm__("24") = 16384;                     \
        register u64 o3 __asm__("25") = 24576;                     \
        u64 t0 = timebase();                                       \
        __asm__ volatile (                                         \
            LOOP_BEGIN body LOOP_END                               \
            : "+r"(p)                                              \
            : [n] "r"(n), "r"(c), "r"(h), "r"(o1), "r"(o2), "r"(o3) \
            : "r10", "r11", "r22", "r26", "r27", "r28", "r29",     \
              "ctr", "memory");                                    \
        mem_head = p;                                              \
        return timebase() - t0;                                    \
    }

CHASE(loop_t, L T NOP LD)
CHASE(loop_t_s3, L T S3 NOP LD)
CHASE(loop_t_s6, L T S6 NOP LD)
CHASE(loop_t_s7, L T S7 NOP LD)
CHASE(loop_s3, L S3 NOP LD)
CHASE(loop_t_h1_s6, L T H3 S6 NOP LD)
CHASE(loop_t_h3_s3, L T EARLY3 S3 NOP LD)
CHASE(loop_t_h3_s4, L T EARLY3 S4 NOP LD)
CHASE(loop_t_h3, L T EARLY3 NOP LD)
CHASE(loop_t_h7, L T EARLY3 EARLY3 H3 LD)
CHASE(loop_t_s1_h6, L T S1 H3 H3 H3 H3 H3 H3 LD)
CHASE(loop_t_s3_late4, L T S3 H0 H1 H2 H3 LD)
CHASE(loop_t_s3_late3, L T S3 H0 H1 H2 NOP LD)
CHASE(loop_t_s3_t, L T S3 T LD)
CHASE(loop_t_s6_t, L T S6 T LD)
CHASE(loop_t_h1_s5_t, L T H3 S5 T LD)
CHASE(loop_t_h3_s3_t, L T EARLY3 S3 T LD)
CHASE(loop_t_s3_late3_t, L T S3 H0 H1 H2 T LD)

int main(void)
{
    unsigned i;
    const u64 n = 1ull << ITER_LOG2;

    for (i = 0; i < PAYLOAD; i++)
        out[i] = 0;
    mem_head = build_ring(mem_ring, MEM_BYTES);

    TIMED(0, loop_t(n));
    TIMED(1, loop_t_s3(n));
    TIMED(2, loop_t_s6(n));
    TIMED(3, loop_t_s7(n));
    TIMED(4, loop_s3(n));
    TIMED(5, loop_t_h1_s6(n));
    TIMED(6, loop_t_h3_s3(n));
    TIMED(7, loop_t_h3_s4(n));
    TIMED(8, loop_t_h3(n));
    TIMED(9, loop_t_h7(n));
    TIMED(10, loop_t_s1_h6(n));
    TIMED(11, loop_t_s3_late4(n));
    TIMED(12, loop_t_s3_late3(n));
    TIMED(13, loop_t_s3_t(n));
    TIMED(14, loop_t_s6_t(n));
    TIMED(15, loop_t_h1_s5_t(n));
    TIMED(16, loop_t_h3_s3_t(n));
    TIMED(17, loop_t_s3_late3_t(n));

    put(2 * LOOPS, mem_head);
    put(2 * LOOPS + 1, REPS);
    put(2 * LOOPS + 2, ITER_LOG2);
    put(2 * LOOPS + 3, 0x50505448ull);

    cgov_write_frame(out, PAYLOAD);
    return 0;
}
