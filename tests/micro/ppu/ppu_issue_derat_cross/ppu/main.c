/* PPU probe: what a load across a 4 KB block boundary costs when the data
 * ERAT holds neither, the first, the second or both of its blocks. Each
 * loop runs a fixed body ITER times between two time-base reads, REPS
 * times, and records the smallest and the largest delta. The loop branch
 * is bdnz.
 *
 * The data ERAT has 32 classes of 2 ways, and the low 5 bits of an
 * address's 4 KB block number pick the class. Z is 128 KB aligned, so the
 * block at Z + 0x1000 * n is in class n mod 32. A block misses the ERAT
 * when two other blocks of its class are used between two of its uses.
 *
 *   H   one line of buffer A in L1 set 5. Every pass loads it twice, so
 *       each load of H hits the L1.
 *   X   the doubleword at Z + 0xFFC: the last 4 bytes of block 0 (class 0)
 *       and the first 4 bytes of block 1 (class 1), two L1 lines.
 *   T   a plain doubleword load of an L1-held line, on the chain.
 *
 * The program loads every line before the timed loops, so each load hits
 * the L1. r12 is the chain: r10 holds H, each line holds zero, and a load
 * on the chain is followed by `add 12,10,11`, so r12 stays H and the next
 * load's address waits for the one before.
 *
 *   P   = ld 11,0(12); add 12,10,11                        H
 *   T_r = ld 11,0(r); add 12,10,11
 *   TN  = nop; addis 25,25,1; rlwinm 25,25,0,13,31
 *   W(k) = k x mulld 12,12,15                              (r15 = 1)
 *
 * The Ts of a loop are in lines of sets of their own. A block misses when
 * its class holds three blocks that the loop uses.
 *
 *   loop  body              Ts and X
 *   0     P TN P W(40)
 *   1     P T21 T22 T23 P W(40)   three blocks of class 6: all miss
 *   2     P T21 T22 T23 P W(40)   blocks of classes 8, 9 and 10: all hit
 *   3     P X T21 T22 P W(40)     T in two blocks of class 0: X misses
 *                                 its first block and hits its second
 *   4     P X T21 T22 P W(40)     T in two blocks of class 1: X hits its
 *                                 first block and misses its second
 *   5     P X T21 T22 P W(40)     T in blocks of classes 12 and 13: X
 *                                 hits both
 *   6     P X T21 T22 T23 T24 P W(40)
 *                                 T21, T22 in blocks of class 0, T23, T24
 *                                 in blocks of class 1: X misses both
 *   7     P TN P W(40)            loop 0 again, last
 *
 * X is the load `ld 11,0(26)`; add 12,10,11.
 *
 * Payload: big-endian u64 words. Loop i's smallest delta is word 2i and
 * its largest word 2i + 1.
 *   word
 *  16  the low 17 bits of the buffers' addresses, ORed (0)
 *  17  REPS
 *  18  log2 of ITER
 *  19  0x50504358 ("PPCX"): the probe wrote every word
 */

#include <sys/process.h>
#include <sys/tty.h>

#include "cgov_lv2.h"
#include "cgov_ppu.h"
#include "cgov_out.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define LOOPS     8
#define WORDS     (2 * LOOPS + 4)
#define PAYLOAD   (WORDS * 8)
#define REPS      9
#define ITER_LOG2 12

#define A_BYTES (64u * 1024u)
#define Z_BYTES (384u * 1024u)

static volatile unsigned char out[PAYLOAD] __attribute__((aligned(128)));

static unsigned char a_buf[A_BYTES] __attribute__((aligned(65536)));
static unsigned char z_buf[Z_BYTES] __attribute__((aligned(131072)));

#define EA(p) ((u64)(unsigned long)(const void *)(p))
#define Z(off) (EA(z_buf) + (off))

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
#define T(r) "ld 11,0(" #r ")\n" "add 12,10,11\n"
#define TN "nop\n" "addis 25,25,1\n" "rlwinm 25,25,0,13,31\n"
#define W(k) ".rept " #k "\n" "mulld 12,12,15\n" ".endr\n"

#define PROBE(name, x)                                                  \
    static u64 __attribute__((noinline))                                \
    name(u64 n, const u64 *l)                                           \
    {                                                                   \
        register u64 h __asm__("10") = EA(a_buf) + 5u * 128u;           \
        register u64 p __asm__("12") = EA(a_buf) + 5u * 128u;           \
        register u64 one __asm__("15") = 1;                             \
        register u64 t1 __asm__("21") = l[0];                           \
        register u64 t2 __asm__("22") = l[1];                           \
        register u64 t3 __asm__("23") = l[2];                           \
        register u64 t4 __asm__("24") = l[3];                           \
        register u64 xa __asm__("26") = Z(0xffc);                       \
        u64 t0 = timebase();                                            \
        __asm__ volatile (                                              \
            LOOP_BEGIN P x P W(40) LOOP_END                             \
            : "+r"(p)                                                   \
            : [n] "r"(n), "r"(h), "r"(one), "r"(t1), "r"(t2),           \
              "r"(t3), "r"(t4), "r"(xa)                                 \
            : "r11", "r25", "ctr", "memory");                           \
        return timebase() - t0;                                         \
    }

PROBE(loop_tn, TN)
PROBE(loop_t3, T(21) T(22) T(23))
PROBE(loop_x2, T(26) T(21) T(22))
PROBE(loop_x4, T(26) T(21) T(22) T(23) T(24))

/* The lines each loop's Ts load, in sets of the loop's own. */
static const u64 LINES[LOOPS][4] = {
    { 0, 0, 0, 0 },
    { 0x6200, 0x26200, 0x46200, 0 },    /* class 6, set 4 */
    { 0x8400, 0x9400, 0xa400, 0 },      /* classes 8, 9, 10 */
    { 0x20600, 0x40600, 0, 0 },         /* class 0, set 12 */
    { 0x21800, 0x41800, 0, 0 },         /* class 1, set 48 */
    { 0xcc00, 0xdc00, 0, 0 },           /* classes 12, 13 */
    { 0x20a00, 0x40a00, 0x21e00, 0x41e00 },
    { 0, 0, 0, 0 },
};

/* Load the byte at `a`, so its line is in the L1 and its block in the
 * ERAT. */
static void touch(u64 a)
{
    (void)*(volatile const unsigned char *)a;
}

int main(void)
{
    unsigned i, j;
    const u64 n = 1ull << ITER_LOG2;
    u64 lines[LOOPS][4];

    for (i = 0; i < PAYLOAD; i++)
        out[i] = 0;

    for (i = 0; i < LOOPS; i++) {
        for (j = 0; j < 4; j++) {
            lines[i][j] = LINES[i][j] ? Z(LINES[i][j]) : 0;
            if (lines[i][j])
                touch(lines[i][j]);
        }
    }
    touch(Z(0xffb));
    touch(Z(0x1000));

    TIMED(0, loop_tn(n, lines[0]));
    TIMED(1, loop_t3(n, lines[1]));
    TIMED(2, loop_t3(n, lines[2]));
    TIMED(3, loop_x2(n, lines[3]));
    TIMED(4, loop_x2(n, lines[4]));
    TIMED(5, loop_x2(n, lines[5]));
    TIMED(6, loop_x4(n, lines[6]));
    TIMED(7, loop_tn(n, lines[7]));

    put(2 * LOOPS, (EA(a_buf) & 0xFFFFull) | (EA(z_buf) & 0x1FFFFull));
    put(2 * LOOPS + 1, REPS);
    put(2 * LOOPS + 2, ITER_LOG2);
    put(2 * LOOPS + 3, 0x50504358ull);

    cgov_write_frame(out, PAYLOAD);
    return 0;
}
