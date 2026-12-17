/* PPU probe: what a caching-inhibited store after a caching-inhibited
 * load costs, by which of the two misses the data ERAT, and how long a
 * sync or eieio after a caching-inhibited store waits. RSX local memory
 * is caching-inhibited for a game process, so libgcm brings up an RSX
 * context first. Each loop runs a fixed body ITER times between two
 * time-base reads, REPS times, and records the smallest and the largest
 * delta. The loop branch is bdnz.
 *
 * The frame is the ppu_issue_derat_inhibited probe's: the same H, M and
 * J sites, the same chain and the same names.
 *
 *   H   one line of cacheable buffer A in L1 set 5, 64 KB aligned.
 *   M   4 sites of local memory 128 KB apart, from 1 MB + 12 KB into it.
 *       The 4 blocks share 1 ERAT class, so each first access of a
 *       site's block in a pass misses the ERAT.
 *   J   4 sites of local memory 8 KB apart, from 2 MB + 4 KB into it.
 *       Each access hits the ERAT.
 *
 *   P     = ld 11,0(12); add 12,10,11                      H
 *   AN    = addis 25,25,1; rlwinm 25,25,0,13,31             no site
 *   AM    = addis 20,20,2; rlwinm 20,20,0,13,31             next M site
 *   AJ    = addi 26,26,8192; rlwinm 26,26,0,17,31           next J site
 *   L1(M) = lwzx 16,21,20    L1(J) = lwzx 16,23,26          the site
 *   S1(M) = stwx 11,21,20    S1(J) = stwx 11,23,26          the site
 *   S2(M) = stwx 11,22,20    S2(J) = stwx 11,24,26          2 KB on
 *   W(k)  = k x mulld 12,12,15                             (r15 = 1)
 *
 *   loop
 *   0   P nop   nop    AN    P W(40)
 *   1   P L1J   nop    AJ    P W(40)
 *   2   P L1M   S2M    AM    P W(40)   the derat_inhibited loop 7
 *   3   P L1M   S2J    AM AJ P W(40)   the load misses the ERAT
 *   4   P L1J   S2M    AM AJ P W(40)   the store misses the ERAT
 *   5   P nop   sync   AJ    P W(40)
 *   6   P S1J   sync   AJ    P W(40)
 *   7   P nop   eieio  AJ    P W(40)
 *   8   P S1J   eieio  AJ    P W(40)
 *   9   P L1M   S2M    AM    P W(20)
 *   10  P L1M   S2M    AM    P W(80)
 *   11  P nop   nop    AN    P W(20)
 *   12  P S1M   nop    AM    P W(20)
 *   13  P nop   nop    AN    P W(40)   loop 0 again, last
 *
 * The offsets carry over from run to run.
 *
 * Payload: big-endian u64 words. Loop i's smallest delta is word 2i and
 * its largest word 2i + 1.
 *   word
 *  28  rsxInit rc (0xFFFFFFFFFFFFFFFF when not sent)
 *  29  the local memory address from gcmGetConfiguration, zero-extended
 *  30  the low 16 bits of A's address and the low 20 bits of the local
 *      memory address, ORed (0)
 *  31  REPS
 *  32  log2 of ITER
 *  33  0x50504953 ("PPIS"): the probe wrote every word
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

#define LOOPS     14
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

#define PROBE(name, a, b, adv, k)                                       \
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
            LOOP_BEGIN P a b adv P W(k) LOOP_END                        \
            : "+r"(p), "+r"(m_o), "+r"(n_o), "+r"(j_o)                  \
            : [n] "r"(n), "r"(h), "r"(one), "r"(m_1), "r"(m_2),         \
              "r"(j_1), "r"(j_2)                                        \
            : "r11", "r16", "ctr", "memory");                           \
        m_off = m_o;                                                    \
        n_off = n_o;                                                    \
        j_off = j_o;                                                    \
        return timebase() - t0;                                         \
    }

PROBE(loop_base, NOP, NOP, AN, 40)
PROBE(loop_lj, L1J, NOP, AJ, 40)
PROBE(loop_lsm, L1M, S2M, AM, 40)
PROBE(loop_lm_sj, L1M, S2J, AM AJ, 40)
PROBE(loop_lj_sm, L1J, S2M, AM AJ, 40)
PROBE(loop_sync, NOP, SYNC, AJ, 40)
PROBE(loop_sj_sync, S1J, SYNC, AJ, 40)
PROBE(loop_eieio, NOP, EIEIO, AJ, 40)
PROBE(loop_sj_eieio, S1J, EIEIO, AJ, 40)
PROBE(loop_lsm_short, L1M, S2M, AM, 20)
PROBE(loop_lsm_long, L1M, S2M, AM, 80)
PROBE(loop_base_short, NOP, NOP, AN, 20)
PROBE(loop_sm_short, S1M, NOP, AM, 20)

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
    TIMED(1, loop_lj(n));
    TIMED(2, loop_lsm(n));
    TIMED(3, loop_lm_sj(n));
    TIMED(4, loop_lj_sm(n));
    TIMED(5, loop_sync(n));
    TIMED(6, loop_sj_sync(n));
    TIMED(7, loop_eieio(n));
    TIMED(8, loop_sj_eieio(n));
    TIMED(9, loop_lsm_short(n));
    TIMED(10, loop_lsm_long(n));
    TIMED(11, loop_base_short(n));
    TIMED(12, loop_sm_short(n));
    TIMED(13, loop_base(n));

    put(2 * LOOPS + 2, (EA(a_buf) & 0xFFFFull) | (local & 0xFFFFFull));
    put(2 * LOOPS + 3, REPS);
    put(2 * LOOPS + 4, ITER_LOG2);
    put(2 * LOOPS + 5, 0x50504953ull);

    cgov_write_frame(out, PAYLOAD);
    return 0;
}
