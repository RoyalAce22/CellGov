/* PPU probe: what a caching-inhibited load waits for after 1, 2, 4 and 8
 * memory touches. RSX local memory is caching-inhibited for a game
 * process, so libgcm brings up an RSX context first. Each loop runs a
 * fixed body ITER times between two time-base reads, REPS times, and
 * records the smallest and the largest delta. The loop branch is bdnz.
 *
 * The L1 picks a line's set from address bits 7 to 12. Every buffer is
 * 64 KB aligned.
 *
 *   H   one line of the 64 KB buffer A, in L1 set 37. Every pass loads
 *       it, so each load of H hits the L1.
 *   O   lines of a 4 MB buffer 256 bytes apart, in sets that H does not
 *       use. Each touch reaches memory.
 *   J   one word of local memory 1 MB + 12 KB into it. Its 4 KB block
 *       shares no data ERAT class with H's block, and every pass loads
 *       it, so the ERAT holds it.
 *
 * r12 is the chain: r10 holds A + 640, H holds zero, and each load on
 * the chain is followed by `add 12,10,11`, so r12 stays A + 640 and the
 * next load's address waits for the one before. The inhibited load's
 * target feeds the chain through `and 11,16,22`, and r22 holds zero.
 *
 *   P      = ld 11,4096(12); add 12,10,11                    H
 *   ILD    = lwz 16,0(21); and 11,16,22; add 12,10,11        J
 *   OD(k)  = k x (dcbt 28,27; addi 27,27,256); rlwinm 27,27,0,10,31
 *   ON(k)  = OD(k) with nop for each dcbt
 *   I(n)   = n x addi 9,8,1                                  (r8 = 0)
 *   W(k)   = k x mulld 12,12,15                              (r15 = 1)
 *
 *   loop
 *   0   P ON(1) ILD P W(80)
 *   1   P OD(1) ILD P W(80)
 *   2   P ON(2) ILD P W(80)
 *   3   P OD(2) ILD P W(80)
 *   4   P ON(4) ILD P W(80)
 *   5   P OD(4) ILD P W(80)
 *   6   P ON(8) I(200) ILD P W(80)
 *   7   P OD(8) I(200) ILD P W(80)
 *
 * Each odd loop sends touches and each even loop sends nops in their
 * place. W(k) lets the touches go before the next pass. The offsets
 * carry over from run to run.
 *
 * Payload: big-endian u64 words. Loop i's smallest delta is word 2i and
 * its largest word 2i + 1.
 *   word
 *  16  rsxInit rc (0xFFFFFFFFFFFFFFFF when not sent)
 *  17  the local memory address from gcmGetConfiguration, zero-extended
 *  18  the low 16 bits of the two buffers' addresses and the low 20 bits
 *      of the local memory address, ORed (0)
 *  19  REPS
 *  20  log2 of ITER
 *  21  0x50504943 ("PPIC"): the probe wrote every word
 */

#include <sys/memory.h>
#include <sys/process.h>
#include <sys/tty.h>
#include <rsx/gcm_sys.h>
#include <rsx/rsx.h>

#include "cgov_lv2.h"
#include "cgov_ppu.h"
#include "cgov_out.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define HOST_SIZE (1024 * 1024)
#define CMD_SIZE  0x10000

#define LOOPS     8
#define WORDS     (2 * LOOPS + 6)
#define PAYLOAD   (WORDS * 8)
#define REPS      5
#define ITER_LOG2 12

#define A_BYTES   (64u * 1024u)
#define O_BYTES   (4u * 1024u * 1024u + 64u * 1024u)
#define J_SITE    0x103000u

static volatile unsigned char out[PAYLOAD] __attribute__((aligned(128)));

static unsigned char a_buf[A_BYTES] __attribute__((aligned(65536)));
static unsigned char o_buf[O_BYTES] __attribute__((aligned(65536)));
static gcmContextData *context;
static u64 local;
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

#define P   "ld 11,4096(12)\n" "add 12,10,11\n"
#define ILD "lwz 16,0(21)\n" "and 11,16,22\n" "add 12,10,11\n"
#define OD(k)                                                      \
    ".rept " #k "\n" ".long 0x7c1cda2c\n" "addi 27,27,256\n" ".endr\n" \
    "rlwinm 27,27,0,10,31\n"
#define ON(k)                                                      \
    ".rept " #k "\n" "nop\n" "addi 27,27,256\n" ".endr\n"          \
    "rlwinm 27,27,0,10,31\n"
#define I(n) ".rept " #n "\n" "addi 9,8,1\n" ".endr\n"
#define W(k) ".rept " #k "\n" "mulld 12,12,15\n" ".endr\n"

#define PROBE(name, body)                                          \
    static u64 __attribute__((noinline)) name(u64 n)               \
    {                                                              \
        register u64 zero8 __asm__("8") = 0;                       \
        register u64 base __asm__("10") = EA(a_buf) + 640;         \
        register u64 p __asm__("12") = EA(a_buf) + 640;            \
        register u64 one __asm__("15") = 1;                        \
        register u64 site __asm__("21") = local + J_SITE;          \
        register u64 zero __asm__("22") = 0;                       \
        register u64 oo __asm__("27") = o_off;                     \
        register u64 ob __asm__("28") = EA(o_buf);                 \
        u64 t0 = timebase();                                       \
        __asm__ volatile (                                         \
            LOOP_BEGIN body LOOP_END                               \
            : "+r"(p), "+r"(oo)                                    \
            : [n] "r"(n), "r"(base), "r"(one), "r"(site),          \
              "r"(zero), "r"(ob), "r"(zero8)                       \
            : "r9", "r11", "r16", "ctr", "memory");                \
        o_off = oo;                                                \
        return timebase() - t0;                                    \
    }

PROBE(loop_n1, P ON(1) ILD P W(80))
PROBE(loop_d1, P OD(1) ILD P W(80))
PROBE(loop_n2, P ON(2) ILD P W(80))
PROBE(loop_d2, P OD(2) ILD P W(80))
PROBE(loop_n4, P ON(4) ILD P W(80))
PROBE(loop_d4, P OD(4) ILD P W(80))
PROBE(loop_n8i, P ON(8) I(200) ILD P W(80))
PROBE(loop_d8i, P OD(8) I(200) ILD P W(80))

int main(void)
{
    sys_mem_addr_t host = 0;
    gcmConfiguration config;
    unsigned i;
    u64 rc;
    const u64 n = 1ull << ITER_LOG2;

    for (i = 0; i < PAYLOAD; i++)
        out[i] = 0;
    put(2 * LOOPS, ~0ull);

    if (sysMemoryAllocate(HOST_SIZE, SYS_MEMORY_PAGE_SIZE_1M, &host) != 0) {
        cgov_write_frame(out, PAYLOAD);
        return 1;
    }
    rc = (u64)(s64)rsxInit(&context, CMD_SIZE, HOST_SIZE, (void *)(unsigned long)host);
    put(2 * LOOPS, rc);
    if (rc != 0) {
        cgov_write_frame(out, PAYLOAD);
        return 1;
    }
    gcmGetConfiguration(&config);
    local = (u64)(unsigned long)(volatile void *)config.localAddress;
    put(2 * LOOPS + 1, local);

    TIMED(0, loop_n1(n));
    TIMED(1, loop_d1(n));
    TIMED(2, loop_n2(n));
    TIMED(3, loop_d2(n));
    TIMED(4, loop_n4(n));
    TIMED(5, loop_d4(n));
    TIMED(6, loop_n8i(n));
    TIMED(7, loop_d8i(n));

    put(2 * LOOPS + 2,
        ((EA(a_buf) | EA(o_buf)) & 0xFFFFull) | (local & 0xFFFFFull));
    put(2 * LOOPS + 3, REPS);
    put(2 * LOOPS + 4, ITER_LOG2);
    put(2 * LOOPS + 5, 0x50504943ull);

    cgov_write_frame(out, PAYLOAD);
    return 0;
}
