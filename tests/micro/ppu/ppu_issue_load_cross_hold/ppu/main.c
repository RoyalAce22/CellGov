/* PPU probe: whether an integer load across a 32-byte sector holds the
 * instructions after it for the load's data when its line is already on
 * its way from a touch, or when a store to some of its bytes forwards to
 * it. Each loop runs a fixed body ITER times between two time-base reads,
 * REPS times, and records the smallest and the largest delta. The loop
 * branch is bdnz. No load in a loop waits for another: r23 counts up 37
 * lines a pass and picks the pass's line. 37 and the number of lines in a
 * buffer share no factor, so a line of a buffer comes round again only
 * after every other line of it.
 *
 * Two buffers. The 256 KB L2 buffer (r20) comes round after 2048 passes,
 * so each pass reads a line the L2 holds and the 32 KB L1 does not. The
 * 8 MB memory buffer (r21) comes round after 65536 passes, so each pass
 * reads a line that neither cache holds.
 *
 *   PM   = rlwinm 10,23,0,9,24; add 10,10,21   r10: a line of the 8 MB buffer
 *   PL   = rlwinm 10,23,0,14,24; add 10,10,20  r10: a line of the 256 KB buffer
 *   TCH  = dcbt 0,r10
 *   STD  = std 6,24(r10)                       bytes 24 to 31
 *   WORK = 32 x (addi 24,24,1; addi 25,25,1; addi 26,26,1; addi 27,27,1)
 *   NEXT = addi 23,23,4736
 *   XLD  = ld 5,28(r10)    bytes 28 to 35, across the sector at 32
 *   YLD  = ld 5,24(r10)    bytes 24 to 31, in one sector
 *
 *   loop  body                      r10's line
 *   0     PM; TCH; XLD; WORK; NEXT  memory, touched just before the load
 *   1     PM; TCH; YLD; WORK; NEXT  memory, touched just before the load
 *   2     PM; XLD; WORK; NEXT       memory
 *   3     PM; YLD; WORK; NEXT       memory
 *   4     PL; TCH; XLD; WORK; NEXT  L2, touched just before the load
 *   5     PL; TCH; YLD; WORK; NEXT  L2, touched just before the load
 *   6     PL; XLD; WORK; NEXT       L2
 *   7     PL; YLD; WORK; NEXT       L2
 *   8     PL; STD; XLD; WORK; NEXT  L2, XLD reads bytes 28 to 31 that STD wrote
 *   9     PL; STD; YLD; WORK; NEXT  L2, YLD reads the 8 bytes that STD wrote
 *   10    PM; STD; XLD; WORK; NEXT  memory, as loop 8
 *   11    PM; STD; YLD; WORK; NEXT  memory, as loop 9
 *
 * Nothing reads r5. Loop 0 less loop 1 is what the sector costs a load
 * whose line is in flight; loop 2 less loop 3 is what it costs a load
 * that starts the line's trip itself. Loops 4 to 7 are the same for the
 * L2. Loop 8 less loop 9, and loop 10 less loop 11, are what the sector
 * costs a load that a store forwards to.
 *
 * Payload: big-endian u64 words. Loop i's smallest delta is word 2i and
 * its largest word 2i + 1.
 *   word
 *   24  r23 after the last pass, plus r24 to r27 (keeps each loop live)
 *   25  REPS
 *   26  log2 of ITER
 *   27  0x504C4348 ("PLCH"): the probe wrote every word
 */

#include <sys/process.h>
#include <sys/tty.h>

#include "cgov_lv2.h"
#include "cgov_ppu.h"
#include "cgov_out.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define LOOPS     12
#define WORDS     (2 * LOOPS + 4)
#define PAYLOAD   (WORDS * 8)
#define REPS      5
#define ITER_LOG2 12

#define L2_BYTES  (256u * 1024u)
#define MEM_BYTES (8u * 1024u * 1024u)

static volatile unsigned char out[PAYLOAD] __attribute__((aligned(128)));

static unsigned char l2buf[L2_BYTES] __attribute__((aligned(65536)));
static unsigned char membuf[MEM_BYTES] __attribute__((aligned(65536)));
static u64 pass;
static u64 live;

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

#define PM    "rlwinm 10,23,0,9,24\n" "add 10,10,21\n"
#define PL    "rlwinm 10,23,0,14,24\n" "add 10,10,20\n"
#define TCH   ".long 0x7c00522c\n"
#define STD   "std 6,24(10)\n"
#define XLD   "ld 5,28(10)\n"
#define YLD   "ld 5,24(10)\n"
#define W1    "addi 24,24,1\n" "addi 25,25,1\n"                   \
              "addi 26,26,1\n" "addi 27,27,1\n"
#define W2    W1 W1
#define W4    W2 W2
#define W8    W4 W4
#define W16   W8 W8
#define WORK  W16 W16
#define NEXT  "addi 23,23,4736\n"

#define PASSES(name, body)                                         \
    static u64 __attribute__((noinline)) name(u64 n)               \
    {                                                              \
        register u64 q __asm__("23") = pass;                       \
        register u64 c __asm__("20") = EA(l2buf);                  \
        register u64 m __asm__("21") = EA(membuf);                 \
        register u64 v __asm__("6") = 0x0102030405060708ull;       \
        register u64 a __asm__("24") = 0;                          \
        register u64 b __asm__("25") = 0;                          \
        register u64 d __asm__("26") = 0;                          \
        register u64 e __asm__("27") = 0;                          \
        u64 t0 = timebase();                                       \
        __asm__ volatile (                                         \
            LOOP_BEGIN body LOOP_END                               \
            : "+r"(q), "+r"(a), "+r"(b), "+r"(d), "+r"(e)          \
            : [n] "r"(n), "r"(c), "r"(m), "r"(v)                   \
            : "r5", "r10", "ctr", "memory");                       \
        u64 t1 = timebase();                                       \
        pass = q;                                                  \
        live += a + b + d + e;                                     \
        return t1 - t0;                                            \
    }

PASSES(loop0, PM TCH XLD WORK NEXT)
PASSES(loop1, PM TCH YLD WORK NEXT)
PASSES(loop2, PM XLD WORK NEXT)
PASSES(loop3, PM YLD WORK NEXT)
PASSES(loop4, PL TCH XLD WORK NEXT)
PASSES(loop5, PL TCH YLD WORK NEXT)
PASSES(loop6, PL XLD WORK NEXT)
PASSES(loop7, PL YLD WORK NEXT)
PASSES(loop8, PL STD XLD WORK NEXT)
PASSES(loop9, PL STD YLD WORK NEXT)
PASSES(loop10, PM STD XLD WORK NEXT)
PASSES(loop11, PM STD YLD WORK NEXT)

int main(void)
{
    unsigned i;
    const u64 n = 1ull << ITER_LOG2;

    for (i = 0; i < PAYLOAD; i++)
        out[i] = 0;
    for (i = 0; i < L2_BYTES; i += 128)
        l2buf[i] = (unsigned char)i;
    for (i = 0; i < MEM_BYTES; i += 128)
        membuf[i] = (unsigned char)i;

    TIMED(0, loop0(n));
    TIMED(1, loop1(n));
    TIMED(2, loop2(n));
    TIMED(3, loop3(n));
    TIMED(4, loop4(n));
    TIMED(5, loop5(n));
    TIMED(6, loop6(n));
    TIMED(7, loop7(n));
    TIMED(8, loop8(n));
    TIMED(9, loop9(n));
    TIMED(10, loop10(n));
    TIMED(11, loop11(n));

    put(2 * LOOPS, pass + live);
    put(2 * LOOPS + 1, REPS);
    put(2 * LOOPS + 2, ITER_LOG2);
    put(2 * LOOPS + 3, 0x504C4348ull);

    cgov_write_frame(out, PAYLOAD);
    return 0;
}
