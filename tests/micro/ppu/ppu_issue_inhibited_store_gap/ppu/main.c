/* PPU probe: what a caching-inhibited store after a caching-inhibited
 * load costs with 0 to 512 independent addi between them, by which of
 * the two misses the data ERAT. RSX local memory is caching-inhibited for
 * a game process, so libgcm brings up an RSX context first. Each loop
 * runs a fixed body ITER times between two time-base reads, REPS times,
 * and records the smallest and the largest delta. The loop branch is
 * bdnz.
 *
 * The frame is the ppu_issue_derat_inhibited probe's: the same H, M and
 * J sites, the same chain and the same names. Every loop but the base
 * loops advances both the M and the J site, so each M access misses the
 * data ERAT and each J access hits it.
 *
 *   P     = ld 11,0(12); add 12,10,11                      H
 *   AN    = addis 25,25,1; rlwinm 25,25,0,13,31             no site
 *   AM    = addis 20,20,2; rlwinm 20,20,0,13,31             next M site
 *   AJ    = addi 26,26,8192; rlwinm 26,26,0,17,31           next J site
 *   L1(M) = lwzx 16,21,20    L1(J) = lwzx 16,23,26          the site
 *   S2(M) = stwx 11,22,20    S2(J) = stwx 11,24,26          2 KB on
 *   G(k)  = k x addi 9,8,1                                 independent
 *   W(k)  = k x mulld 12,12,15                             (r15 = 1)
 *
 *   loop
 *   0   P nop  G(0)    nop  AN AN P W(40)
 *   1   P nop  G(512)  nop  AN AN P W(40)
 *   2   P L1M  G(0)    nop  AM AJ P W(40)
 *   3   P L1M  G(512)  nop  AM AJ P W(40)
 *   4   P L1J  G(0)    nop  AM AJ P W(40)
 *   5   P L1J  G(512)  nop  AM AJ P W(40)
 *   6   P L1M  G(0)    S2M  AM AJ P W(40)
 *   7   P L1M  G(8)    S2M  AM AJ P W(40)
 *   8   P L1M  G(32)   S2M  AM AJ P W(40)
 *   9   P L1M  G(128)  S2M  AM AJ P W(40)
 *   10  P L1M  G(512)  S2M  AM AJ P W(40)
 *   11  P L1J  G(0)    S2J  AM AJ P W(40)
 *   12  P L1J  G(8)    S2J  AM AJ P W(40)
 *   13  P L1J  G(32)   S2J  AM AJ P W(40)
 *   14  P L1J  G(128)  S2J  AM AJ P W(40)
 *   15  P L1J  G(512)  S2J  AM AJ P W(40)
 *   16  P L1J  G(0)    S2M  AM AJ P W(40)
 *   17  P L1J  G(8)    S2M  AM AJ P W(40)
 *   18  P L1J  G(32)   S2M  AM AJ P W(40)
 *   19  P L1J  G(128)  S2M  AM AJ P W(40)
 *   20  P L1J  G(512)  S2M  AM AJ P W(40)
 *   21  P L1M  G(0)    S2J  AM AJ P W(40)
 *   22  P L1M  G(8)    S2J  AM AJ P W(40)
 *   23  P L1M  G(32)   S2J  AM AJ P W(40)
 *   24  P L1M  G(128)  S2J  AM AJ P W(40)
 *   25  P L1M  G(512)  S2J  AM AJ P W(40)
 *   26  P nop  G(0)    nop  AN AN P W(40)
 *
 * The last loop runs loop 0 again.
 *
 * The offsets carry over from run to run.
 *
 * Payload: big-endian u64 words. Loop i's smallest delta is word 2i and
 * its largest word 2i + 1.
 *   word
 *  54  rsxInit rc (0xFFFFFFFFFFFFFFFF when not sent)
 *  55  the local memory address from gcmGetConfiguration, zero-extended
 *  56  the low 16 bits of A's address and the low 20 bits of the local
 *      memory address, ORed (0)
 *  57  REPS
 *  58  log2 of ITER
 *  59  0x50504947 ("PPIG"): the probe wrote every word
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

#define LOOPS     27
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
#define S2M   "stwx 11,22,20\n"
#define S2J   "stwx 11,24,26\n"
#define SYNC  "sync\n"
#define EIEIO "eieio\n"
#define NOP   "nop\n"
#define W(k)  ".rept " #k "\n" "mulld 12,12,15\n" ".endr\n"
#define G(k)  ".rept " #k "\n" "addi 9,8,1\n" ".endr\n"

#define PROBE(name, a, g, c, adv)                                       \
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
            LOOP_BEGIN P a G(g) c adv P W(40) LOOP_END                        \
            : "+r"(p), "+r"(m_o), "+r"(n_o), "+r"(j_o)                  \
            : [n] "r"(n), "r"(h), "r"(one), "r"(m_1), "r"(m_2),         \
              "r"(j_1), "r"(j_2)                                        \
            : "r9", "r11", "r16", "ctr", "memory");                           \
        m_off = m_o;                                                    \
        n_off = n_o;                                                    \
        j_off = j_o;                                                    \
        return timebase() - t0;                                         \
    }

PROBE(loop_base_0, NOP, 0, NOP, AN AN)
PROBE(loop_base_512, NOP, 512, NOP, AN AN)
PROBE(loop_lm_0, L1M, 0, NOP, AM AJ)
PROBE(loop_lm_512, L1M, 512, NOP, AM AJ)
PROBE(loop_lj_0, L1J, 0, NOP, AM AJ)
PROBE(loop_lj_512, L1J, 512, NOP, AM AJ)
PROBE(loop_lm_sm_0, L1M, 0, S2M, AM AJ)
PROBE(loop_lm_sm_8, L1M, 8, S2M, AM AJ)
PROBE(loop_lm_sm_32, L1M, 32, S2M, AM AJ)
PROBE(loop_lm_sm_128, L1M, 128, S2M, AM AJ)
PROBE(loop_lm_sm_512, L1M, 512, S2M, AM AJ)
PROBE(loop_lj_sj_0, L1J, 0, S2J, AM AJ)
PROBE(loop_lj_sj_8, L1J, 8, S2J, AM AJ)
PROBE(loop_lj_sj_32, L1J, 32, S2J, AM AJ)
PROBE(loop_lj_sj_128, L1J, 128, S2J, AM AJ)
PROBE(loop_lj_sj_512, L1J, 512, S2J, AM AJ)
PROBE(loop_lj_sm_0, L1J, 0, S2M, AM AJ)
PROBE(loop_lj_sm_8, L1J, 8, S2M, AM AJ)
PROBE(loop_lj_sm_32, L1J, 32, S2M, AM AJ)
PROBE(loop_lj_sm_128, L1J, 128, S2M, AM AJ)
PROBE(loop_lj_sm_512, L1J, 512, S2M, AM AJ)
PROBE(loop_lm_sj_0, L1M, 0, S2J, AM AJ)
PROBE(loop_lm_sj_8, L1M, 8, S2J, AM AJ)
PROBE(loop_lm_sj_32, L1M, 32, S2J, AM AJ)
PROBE(loop_lm_sj_128, L1M, 128, S2J, AM AJ)
PROBE(loop_lm_sj_512, L1M, 512, S2J, AM AJ)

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

    TIMED(0, loop_base_0(n));
    TIMED(1, loop_base_512(n));
    TIMED(2, loop_lm_0(n));
    TIMED(3, loop_lm_512(n));
    TIMED(4, loop_lj_0(n));
    TIMED(5, loop_lj_512(n));
    TIMED(6, loop_lm_sm_0(n));
    TIMED(7, loop_lm_sm_8(n));
    TIMED(8, loop_lm_sm_32(n));
    TIMED(9, loop_lm_sm_128(n));
    TIMED(10, loop_lm_sm_512(n));
    TIMED(11, loop_lj_sj_0(n));
    TIMED(12, loop_lj_sj_8(n));
    TIMED(13, loop_lj_sj_32(n));
    TIMED(14, loop_lj_sj_128(n));
    TIMED(15, loop_lj_sj_512(n));
    TIMED(16, loop_lj_sm_0(n));
    TIMED(17, loop_lj_sm_8(n));
    TIMED(18, loop_lj_sm_32(n));
    TIMED(19, loop_lj_sm_128(n));
    TIMED(20, loop_lj_sm_512(n));
    TIMED(21, loop_lm_sj_0(n));
    TIMED(22, loop_lm_sj_8(n));
    TIMED(23, loop_lm_sj_32(n));
    TIMED(24, loop_lm_sj_128(n));
    TIMED(25, loop_lm_sj_512(n));
    TIMED(26, loop_base_0(n));

    put(2 * LOOPS + 2, (EA(a_buf) & 0xFFFFull) | (local & 0xFFFFFull));
    put(2 * LOOPS + 3, REPS);
    put(2 * LOOPS + 4, ITER_LOG2);
    put(2 * LOOPS + 5, 0x50504947ull);

    cgov_write_frame(out, PAYLOAD);
    return 0;
}
