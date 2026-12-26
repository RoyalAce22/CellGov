/* PPU probe: which events clear the MSR[FP] and MSR[VXU] bits of a game's
 * PPU thread, and which instructions set them.
 *
 * lv1 refuses get_logical_partition_id (74) from problem state and returns
 * the thread's MSR at the `sc` in r12, as the lv1_sc_unit_use probe shows.
 * That probe also shows that a wake from sys_timer_usleep clears both bits.
 *
 * Each case, in the main thread:
 *   1. sleeps, so that both bits are off;
 *   2. runs the case's USE instructions;
 *   3. sends `sc 1` with number 74, which gives r12 before the event;
 *   4. takes the case's EVENT;
 *   5. sends `sc 1` with number 74 again, which gives r12 after it.
 *
 * lv1's return can raise a pending external interrupt. It then leaves the
 * vector, 0x500, in r11 and the MSR of the interrupt handler in r12, so r12
 * does not show the thread's bits. The probe counts such a raise and sends
 * the `sc 1` again.
 *
 *   USE                               EVENT
 *   0 NONE                            0 NONE
 *   1 FADD    fadd                    1 SYSCALL sys_time_get_timebase_frequency (147)
 *   2 VADD    vaddubm                 2 YIELD   sys_ppu_thread_yield (43), no peer
 *   3 BOTH    fadd, then vaddubm      3 SPIN    sends `sc 1` in a loop
 *   4 LFD     lfd                     4 PREEMPT spins until two helpers finish
 *   5 LVX     lvx                     5 JOIN    joins a helper that still sleeps
 *   6 DST     dst                     6 SLEEP   sys_timer_usleep (141)
 *   7 DSS     dss
 *   8 VRSAVE  mfspr, mtspr of VRSAVE
 *
 * The helpers of a PREEMPT case have a higher priority than main. Each naps
 * until main sets `go` after its first `sc 1`. They then wait for each other
 * and spin for HELPER_SPIN_TB, so they hold the two hardware threads and
 * main loses its own. The longest gap between two of main's time base reads
 * shows that it did. The helper of a JOIN case sleeps for JOIN_SLEEP_US
 * after `go`, so main's join blocks.
 *
 * A SPIN case runs no helper and makes no system call for SPIN_TB. Each
 * round sends `sc 1` and then reads the time base. A round longer than
 * LONG_TB held an interrupt or a switch to another thread. The case counts
 * the long rounds that kept both bits, the rounds that lost both and the
 * rounds that lost one alone. After a loss it runs the USE instructions
 * until an `sc 1` shows both bits, so a switch between fadd and vaddubm
 * counts as no loss of one bit. An event can fall between the `sc 1` and the
 * time base read, so the r12 of the next round decides whether a round kept
 * both bits.
 *
 * Every hypercall and system call here is one that a committed probe sends.
 * The unit instructions are emitted as words, so the build needs no
 * floating-point or vector compiler flag. The probe writes the result file
 * after each case. A build with CASE_LIMIT set runs only the first
 * CASE_LIMIT cases.
 *
 * Payload, big-endian u64 words:
 *   0      DONE once every case ran, 0 before
 *   1      the cases that ran
 *   2      the raises of all the cases
 *   3..7   zero
 *   8 + 12c, the record of case c:
 *     +0  the USE
 *     +1  the EVENT
 *     +2  r12 before the event
 *     +3  r3 of the last `sc 1`
 *     +4  r12 after the event
 *     +5  PREEMPT: the longest gap, in time base ticks; SPIN: the raises in
 *         the rounds that kept both bits
 *     +6  r3 of the event's system call
 *     +7  the first nonzero return code of the helpers' creates and joins
 *     +8  SPIN: the rounds longer than LONG_TB that kept both bits
 *     +9  SPIN: the longest round that kept both bits, in time base ticks
 *     +10 SPIN: the rounds that lost both bits
 *     +11 SPIN: the rounds that lost one bit alone
 */

#include <sys/process.h>
#include <sys/thread.h>
#include <sys/tty.h>

#include "cgov_lv2.h"
#include "cgov_ppu.h"
#include "cgov_out.h"

#define MAIN_PRIORITY   1001
#define HELPER_PRIORITY 900

SYS_PROCESS_PARAM(MAIN_PRIORITY, 0x10000)

#define W_SC1      0x44000022 /* sc with LEV = 1 */
#define W_FADD     0xFC21082A /* fadd f1,f1,f1 */
#define W_VADDUBM  0x10210800 /* vaddubm v1,v1,v1 */
#define W_LFD      0xC8290000 /* lfd f1,0(r9) */
#define W_LVX      0x7C2048CE /* lvx v1,0,r9 */
#define W_DST      0x7C0952AC /* dst r9,r10,0 */
#define W_DSS      0x7C00066C /* dss 0 */
#define W_MFVRSAVE 0x7D2042A6 /* mfspr r9,256 */
#define W_MTVRSAVE 0x7D2043A6 /* mtspr 256,r9 */

#define STR_(x) #x
#define STR(x) STR_(x)

#define NUM_LPAR_ID     74
#define EXTERNAL_VECTOR 0x500

#define TB_HZ           79800000ull
#define RESET_SLEEP_US  1000
#define NAP_US          500
#define JOIN_SLEEP_US   10000
#define SPIN_TB         (TB_HZ / 5)       /* 200 ms */
#define LONG_TB         (TB_HZ / 1000000) /* 1 us */
#define HELPER_SPIN_TB  (TB_HZ / 200)     /* 5 ms */
#define LIMIT_TB        TB_HZ             /* a wait gives up after 1 s */
#define HELPERS         2
#define HELPER_STACK    0x4000

#define DONE 0x554E4954ull /* "UNIT" */

enum { U_NONE, U_FADD, U_VADD, U_BOTH, U_LFD, U_LVX, U_DST, U_DSS, U_VRSAVE };
enum { E_NONE, E_SYSCALL, E_YIELD, E_SPIN, E_PREEMPT, E_JOIN, E_SLEEP };

static const struct { unsigned char use, event; } CASES[] = {
    { U_NONE,   E_NONE },
    { U_BOTH,   E_SYSCALL },
    { U_BOTH,   E_YIELD },
    { U_BOTH,   E_SPIN },
    { U_BOTH,   E_PREEMPT },
    { U_BOTH,   E_JOIN },
    { U_BOTH,   E_SLEEP },
    { U_FADD,   E_SYSCALL },
    { U_FADD,   E_PREEMPT },
    { U_FADD,   E_SLEEP },
    { U_VADD,   E_SYSCALL },
    { U_VADD,   E_PREEMPT },
    { U_VADD,   E_SLEEP },
    { U_LFD,    E_NONE },
    { U_LVX,    E_NONE },
    { U_DST,    E_NONE },
    { U_DSS,    E_NONE },
    { U_VRSAVE, E_NONE },
};
#define NCASES (sizeof(CASES) / sizeof(CASES[0]))
#ifndef CASE_LIMIT
#define CASE_LIMIT NCASES
#endif

#define HEADER_WORDS 8
#define CASE_WORDS   12
#define PAYLOAD      ((HEADER_WORDS + CASE_WORDS * NCASES) * 8)

static volatile unsigned char out[PAYLOAD] __attribute__((aligned(128)));
static unsigned char operand[128] __attribute__((aligned(128)));

static struct cg_thread_param params[HELPERS] __attribute__((aligned(8)));
static unsigned long long tids[HELPERS];
static volatile unsigned int awake[HELPERS], finished[HELPERS];
static volatile unsigned int helper_count, go;
/* The `sc 1` returns that raised an external interrupt. Main alone counts. */
static u64 raises;

CGOV_DEFINE_PUT(out)

/* Sends `sc 1` with number 74, again while lv1's return raises an external
 * interrupt. Returns r12 and stores r3 in *status. */
static u64 sc1(u64 *status)
{
    for (;;) {
        register u64 r3 __asm__("3") = 0;
        register u64 r11 __asm__("11") = NUM_LPAR_ID;
        register u64 r12 __asm__("12") = 0;
        __asm__ volatile (
            ".long " STR(W_SC1) "\n"
            : "+r"(r3), "+r"(r11), "+r"(r12)
            :
            : "r0", "r4", "r5", "r6", "r7", "r8", "r9", "r10", "lr", "ctr",
              "xer", "cr0", "cr1", "cr2", "cr3", "cr4", "cr5", "cr6", "cr7",
              "memory"
        );
        *status = r3;
        if (r11 != EXTERNAL_VECTOR)
            return r12;
        raises++;
    }
}

static void use_unit(unsigned use)
{
    register u64 r9 __asm__("9") = (u64)(unsigned long)operand;
    register u64 r10 __asm__("10") = 0x01010010; /* one 16-byte block */

    switch (use) {
    case U_FADD:
        __asm__ volatile (".long " STR(W_FADD) "\n" ::: "fr1", "memory");
        break;
    case U_VADD:
        __asm__ volatile (".long " STR(W_VADDUBM) "\n" ::: "v1", "memory");
        break;
    case U_BOTH:
        __asm__ volatile (".long " STR(W_FADD) "\n"
                          ".long " STR(W_VADDUBM) "\n"
                          ::: "fr1", "v1", "memory");
        break;
    case U_LFD:
        __asm__ volatile (".long " STR(W_LFD) "\n" :: "r"(r9) : "fr1", "memory");
        break;
    case U_LVX:
        __asm__ volatile (".long " STR(W_LVX) "\n" :: "r"(r9) : "v1", "memory");
        break;
    case U_DST:
        __asm__ volatile (".long " STR(W_DST) "\n" :: "r"(r9), "r"(r10) : "memory");
        break;
    case U_DSS:
        __asm__ volatile (".long " STR(W_DSS) "\n" ::: "memory");
        break;
    case U_VRSAVE:
        __asm__ volatile (".long " STR(W_MFVRSAVE) "\n"
                          ".long " STR(W_MTVRSAVE) "\n"
                          : "+r"(r9) : : "memory");
        break;
    default:
        break;
    }
}

/* A helper: naps until `go`, or for LIMIT_TB. One of a pair then waits for
 * the other and spins for HELPER_SPIN_TB. A lone one sleeps for
 * JOIN_SLEEP_US. */
static void helper_entry(void *arg)
{
    unsigned k = (unsigned)(unsigned long)arg;
    u64 start = timebase();

    while (!go && timebase() - start < LIMIT_TB)
        (void)syscall1_s32(SYS_TIMER_USLEEP, NAP_US);
    awake[k] = 1;
    if (helper_count == 1) {
        (void)syscall1_s32(SYS_TIMER_USLEEP, JOIN_SLEEP_US);
    } else {
        start = timebase();
        while (!awake[HELPERS - 1 - k] && timebase() - start < LIMIT_TB) {
        }
        start = timebase();
        while (timebase() - start < HELPER_SPIN_TB) {
        }
    }
    finished[k] = 1;
    syscall1_noreturn(SYS_PPU_THREAD_EXIT, 0);
    for (;;) { }
}

/* Creates `count` helpers. Returns the first nonzero return code. */
static s32 create_helpers(unsigned count)
{
    unsigned k;
    s32 first = 0;

    helper_count = count;
    go = 0;
    for (k = 0; k < HELPERS; k++)
        awake[k] = finished[k] = 0;
    for (k = 0; k < count; k++) {
        s32 rc = cgov_ppu_thread_create(
            &tids[k], make_thread_param(&params[k], (const void *)&helper_entry),
            k, 0, HELPER_PRIORITY, HELPER_STACK, THREAD_JOINABLE, 0);
        if (rc != 0) {
            tids[k] = 0;
            if (first == 0)
                first = rc;
        }
    }
    return first;
}

static s32 join_helper(unsigned k)
{
    static unsigned long long value;

    if (tids[k] == 0)
        return 0;
    return syscall2_s32(SYS_PPU_THREAD_JOIN, tids[k], (unsigned long)&value);
}

/* Reads the time base until both helpers finish, or for LIMIT_TB. Returns
 * the longest gap between two reads. */
static u64 wait_preempted(void)
{
    u64 start = timebase();
    u64 prev = start, longest = 0;

    for (;;) {
        /* Ahead of the time base read, so the read behind a gap that ends
         * the wait still counts the gap. */
        unsigned int done = finished[0] && finished[1];
        u64 now = timebase();
        if (now - prev > longest)
            longest = now - prev;
        prev = now;
        if (done || now - start >= LIMIT_TB)
            return longest;
    }
}

struct rounds {
    u64 long_kept;    /* rounds over LONG_TB that kept both bits */
    u64 longest_kept; /* the longest round that kept both bits */
    u64 lost_both;    /* rounds that lost both bits */
    u64 lost_one;     /* rounds that lost one bit alone */
    u64 raises_kept;  /* raises in the rounds that kept both bits */
};

/* Sends `sc 1` for SPIN_TB and compares each r12 with `before`. */
static void spin(unsigned use, u64 before, struct rounds *r)
{
    u64 start = timebase();
    u64 prev = start, ahead = 0, status;

    while (prev - start < SPIN_TB) {
        u64 raised = raises;
        u64 r12 = sc1(&status);
        u64 now = timebase();
        u64 length = now - prev;
        prev = now;
        if (r12 != before) {
            u64 lost = r12 ^ before;
            if (lost & (lost - 1))
                r->lost_both++;
            else
                r->lost_one++;
            do {
                use_unit(use);
                prev = timebase();
            } while (sc1(&status) != before && prev - start < SPIN_TB);
            ahead = 0;
            continue;
        }
        r->raises_kept += raises - raised;
        if (ahead > LONG_TB)
            r->long_kept++;
        if (ahead > r->longest_kept)
            r->longest_kept = ahead;
        ahead = length;
    }
}

static void run_case(unsigned c)
{
    const unsigned at = HEADER_WORDS + CASE_WORDS * c;
    const unsigned event = CASES[c].event;
    const unsigned helpers = event == E_PREEMPT ? HELPERS : event == E_JOIN ? 1 : 0;
    u64 before, after, status, gap = 0;
    long long answer = 0;
    struct rounds rounds = { 0, 0, 0, 0, 0 };
    s32 rc, joined;
    unsigned k;

    rc = create_helpers(helpers);
    (void)syscall1_s32(SYS_TIMER_USLEEP, RESET_SLEEP_US);

    use_unit(CASES[c].use);
    before = sc1(&status);
    go = 1;
    switch (event) {
    case E_SYSCALL:
        answer = cgov_sc(SYS_TIME_GET_TIMEBASE_FREQUENCY, 0, 0, 0, 0, 0, 0, 0, 0);
        break;
    case E_YIELD:
        answer = cgov_sc(SYS_PPU_THREAD_YIELD, 0, 0, 0, 0, 0, 0, 0, 0);
        break;
    case E_SPIN:
        spin(CASES[c].use, before, &rounds);
        gap = rounds.raises_kept;
        break;
    case E_PREEMPT:
        gap = wait_preempted();
        break;
    case E_JOIN:
        answer = join_helper(0);
        break;
    case E_SLEEP:
        answer = cgov_sc(SYS_TIMER_USLEEP, RESET_SLEEP_US, 0, 0, 0, 0, 0, 0, 0);
        break;
    default:
        break;
    }
    after = sc1(&status);

    for (k = 0; k < helpers; k++) {
        if (event == E_JOIN)
            break;
        joined = join_helper(k);
        if (rc == 0)
            rc = joined;
    }

    put(at, CASES[c].use);
    put(at + 1, event);
    put(at + 2, before);
    put(at + 3, status);
    put(at + 4, after);
    put(at + 5, gap);
    put(at + 6, (u64)answer);
    put(at + 7, (u64)(s64)rc);
    put(at + 8, rounds.long_kept);
    put(at + 9, rounds.longest_kept);
    put(at + 10, rounds.lost_both);
    put(at + 11, rounds.lost_one);
    put(1, c + 1);
    put(2, raises);
    CGOV_OUT_FILE_WRITE(out, PAYLOAD);
}

int main(void)
{
    unsigned c;

    for (c = 0; c < PAYLOAD; c++)
        out[c] = 0;
    for (c = 0; c < CASE_LIMIT; c++)
        run_case(c);
    if (CASE_LIMIT == NCASES)
        put(0, DONE);

    cgov_write_frame(out, PAYLOAD);
    return 0;
}
