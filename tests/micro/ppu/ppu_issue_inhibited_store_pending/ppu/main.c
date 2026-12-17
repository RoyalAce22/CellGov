/* PPU probe: how long a sync waits for a caching-inhibited store that a
 * caching-inhibited load holds, and for one on an idle bus, and what a
 * store costs after a load whose translation a touch loaded. RSX local
 * memory is caching-inhibited for a game process, so libgcm brings up an
 * RSX context first. Each loop runs a fixed body ITER times between two
 * time-base reads, REPS times, and records the smallest and the largest
 * delta. The loop branch is bdnz.
 *
 * The frame is the ppu_issue_derat_inhibited probe's: the same H, M and
 * J sites, the same chain and the same names. Every loop but the base
 * loops advances both the M and the J site.
 *
 *   P     = ld 11,0(12); add 12,10,11                      H
 *   AN    = addis 25,25,1; rlwinm 25,25,0,13,31             no site
 *   AM    = addis 20,20,2; rlwinm 20,20,0,13,31             next M site
 *   AJ    = addi 26,26,8192; rlwinm 26,26,0,17,31           next J site
 *   L1(M) = lwzx 16,21,20    L1(J) = lwzx 16,23,26          the site
 *   S1(M) = stwx 11,21,20    S1(J) = stwx 11,23,26          the site
 *   S2(M) = stwx 11,22,20    S2(J) = stwx 11,24,26          2 KB on
 *   C1(M) = dcbt 21,20                                     the site
 *   G(k)  = k x addi 9,8,1                                 independent
 *   W(k)  = k x mulld 12,12,15                             (r15 = 1)
 *
 *   loop
 *   0   P nop   nop   nop   nop   AN AN P W(40)
 *   1   P L1J   nop   sync  nop   AM AJ P W(40)
 *   2   P L1J   S2J   sync  nop   AM AJ P W(40)
 *   3   P nop   G(32) L1J   sync  AM AJ P W(40)
 *   4   P S1J   G(32) L1J   sync  AM AJ P W(40)
 *   5   P C1M   L1M   S2M   nop   AM AJ P W(40)
 *   6   P C1M   L1M   nop   nop   AM AJ P W(40)
 *   7   P L1J   S2J   nop   nop   AM AJ P W(40)
 *   8   P L1M   S2M   nop   nop   AM AJ P W(40)
 *   9   P L1J   nop   nop   nop   AM AJ P W(40)
 *   10  P L1M   nop   nop   nop   AM AJ P W(40)
 *   11  P nop   nop   nop   nop   AN AN P W(40)
 *
 * The offsets carry over from run to run.
 *
 * Payload: big-endian u64 words. Loop i's smallest delta is word 2i and
 * its largest word 2i + 1.
 *   word
 *  24  rsxInit rc (0xFFFFFFFFFFFFFFFF when not sent)
 *  25  the local memory address from gcmGetConfiguration, zero-extended
 *  26  the low 16 bits of A's address and the low 20 bits of the local
 *      memory address, ORed (0)
 *  27  REPS
 *  28  log2 of ITER
 *  29  0x50504950 ("PPIP"): the probe wrote every word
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

#define LOOPS     12
#define WORDS     (2 * LOOPS + 6)
#define PAYLOAD   (WORDS * 8)
#define REPS      9
#define ITER_LOG2 12

#define LINE      128
#define A_BYTES   (64u * 1024u)
#define M_SITE    0x103000u
#define J_SITE    0x201000u
#define SECOND    0x800u

static volatile unsigned char out[PAYLOAD] __attribute__((aligned(128)));

static unsigned char a_buf[A_BYTES] __attribute__((aligned(65536)));
static gcmContextData *context;
static u64 local;
static u64 m_off;
static u64 j_off;
static u64 n_off;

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

#define P     "ld 11,0(12)\n" "add 12,10,11\n"
#define AN    "addis 25,25,1\n" "rlwinm 25,25,0,13,31\n"
#define AM    "addis 20,20,2\n" "rlwinm 20,20,0,13,31\n"
#define AJ    "addi 26,26,8192\n" "rlwinm 26,26,0,17,31\n"
#define L1M   "lwzx 16,21,20\n"
#define L1J   "lwzx 16,23,26\n"
#define S1M   "stwx 11,21,20\n"
#define S1J   "stwx 11,23,26\n"
#define C1M   "dcbt 21,20\n"
#define S2M   "stwx 11,22,20\n"
#define S2J   "stwx 11,24,26\n"
#define SYNC  "sync\n"
#define EIEIO "eieio\n"
#define NOP   "nop\n"
#define W(k)  ".rept " #k "\n" "mulld 12,12,15\n" ".endr\n"
#define G(k)  ".rept " #k "\n" "addi 9,8,1\n" ".endr\n"

#define PROBE(name, a, b, c, d, adv)                                       \
    static u64 __attribute__((noinline)) name(u64 n)                    \
    {                                                                   \
        register u64 h __asm__("10") = EA(a_buf) + 5u * LINE;           \
        register u64 p __asm__("12") = EA(a_buf) + 5u * LINE;           \
        register u64 one __asm__("15") = 1;                             \
        register u64 m_o __asm__("20") = m_off;                         \
        register u64 m_1 __asm__("21") = local + M_SITE;                \
        register u64 m_2 __asm__("22") = local + M_SITE + SECOND;       \
        register u64 j_1 __asm__("23") = local + J_SITE;                \
        register u64 j_2 __asm__("24") = local + J_SITE + SECOND;       \
        register u64 n_o __asm__("25") = n_off;                         \
        register u64 j_o __asm__("26") = j_off;                         \
        u64 t0 = timebase();                                            \
        __asm__ volatile (                                              \
            LOOP_BEGIN P a b c d adv P W(40) LOOP_END                        \
            : "+r"(p), "+r"(m_o), "+r"(n_o), "+r"(j_o)                  \
            : [n] "r"(n), "r"(h), "r"(one), "r"(m_1), "r"(m_2),         \
              "r"(j_1), "r"(j_2)                                        \
            : "r9", "r11", "r16", "ctr", "memory");                           \
        m_off = m_o;                                                    \
        n_off = n_o;                                                    \
        j_off = j_o;                                                    \
        return timebase() - t0;                                         \
    }

PROBE(loop_base, NOP, NOP, NOP, NOP, AN AN)
PROBE(loop_lj_sync, L1J, NOP, SYNC, NOP, AM AJ)
PROBE(loop_lj_sj_sync, L1J, S2J, SYNC, NOP, AM AJ)
PROBE(loop_g_lj_sync, NOP, G(32), L1J, SYNC, AM AJ)
PROBE(loop_sj_g_lj_sync, S1J, G(32), L1J, SYNC, AM AJ)
PROBE(loop_cm_lm_sm, C1M, L1M, S2M, NOP, AM AJ)
PROBE(loop_cm_lm, C1M, L1M, NOP, NOP, AM AJ)
PROBE(loop_lj_sj, L1J, S2J, NOP, NOP, AM AJ)
PROBE(loop_lm_sm, L1M, S2M, NOP, NOP, AM AJ)
PROBE(loop_lj, L1J, NOP, NOP, NOP, AM AJ)
PROBE(loop_lm, L1M, NOP, NOP, NOP, AM AJ)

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

    TIMED(0, loop_base(n));
    TIMED(1, loop_lj_sync(n));
    TIMED(2, loop_lj_sj_sync(n));
    TIMED(3, loop_g_lj_sync(n));
    TIMED(4, loop_sj_g_lj_sync(n));
    TIMED(5, loop_cm_lm_sm(n));
    TIMED(6, loop_cm_lm(n));
    TIMED(7, loop_lj_sj(n));
    TIMED(8, loop_lm_sm(n));
    TIMED(9, loop_lj(n));
    TIMED(10, loop_lm(n));
    TIMED(11, loop_base(n));

    put(2 * LOOPS + 2, (EA(a_buf) & 0xFFFFull) | (local & 0xFFFFFull));
    put(2 * LOOPS + 3, REPS);
    put(2 * LOOPS + 4, ITER_LOG2);
    put(2 * LOOPS + 5, 0x50504950ull);

    cgov_write_frame(out, PAYLOAD);
    return 0;
}
