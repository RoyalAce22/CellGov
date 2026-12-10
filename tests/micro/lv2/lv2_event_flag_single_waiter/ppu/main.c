/* PPU probe: what a second thread's sys_event_flag_wait answers while a
 * first thread is already parked on the same event flag, for a flag
 * created single-waiter and for one created multiple-waiter.
 *
 * Two cases, in payload order:
 *   0  type 0x10000 (single waiter)
 *   1  type 0x20000 (multiple waiter), the control
 *
 * For each case:
 *   1. Create the flag, initial value 0, FIFO, not process-shared.
 *   2. Start waiter A, at a higher priority than main. It waits for
 *      bit 1 (OR) with a 1 s timeout, so it returns even if nothing
 *      sets the bit. Main sleeps 20 ms, which parks A.
 *   3. Start waiter B the same way, for bit 2, with a 200 ms timeout.
 *      Main sleeps 20 ms, then reads whether B has returned and, if it
 *      has, its return code: the first two words of the record.
 *   4. Main sets bits 1 and 2 (sc 87), sleeps 20 ms and reads whether
 *      A has returned, then joins A and B and reads their return codes.
 *   5. Main waits for bit 4 itself, with a 20 ms timeout: the flag's
 *      wait queue is empty again, so this wait parks and times out.
 *   6. Main destroys the flag.
 *
 * Payload layout (18 big-endian u32 words, 72 bytes):
 *   +0  u32 step that failed (0 = none; 0x10 * case + 1 = the create,
 *       0x10 * case + 2 = a thread create, 0x10 * case + 3 = a join)
 *   +4  u32 that step's return code
 *   +8  two 32-byte records, one per case:
 *         +0  u32 1 when B had returned 20 ms after it started, else 0
 *         +4  u32 B's return code at that point (0xFFFFFFFF when B had
 *             not returned)
 *         +8  u32 the set's return code
 *         +12 u32 1 when A had returned 20 ms after the set, else 0
 *         +16 u32 A's return code
 *         +20 u32 B's return code once joined
 *         +24 u32 main's own timed wait's return code
 *         +28 u32 the destroy's return code
 */

#include <string.h>

#include <sys/process.h>
#include <sys/thread.h>
#include <sys/tty.h>

#include "cgov_lv2.h"
#include "cgov_out.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define TIMEOUT_A_US  1000000u
#define TIMEOUT_B_US   200000u
#define TIMEOUT_MAIN_US 20000u
#define SETTLE_US       20000u
#define EVENT_OR        0x02

#define TYPE_SINGLE   0x10000u
#define TYPE_MULTIPLE 0x20000u

#define CASES 2
#define NOT_RETURNED 0xFFFFFFFFu

/* Attribute block, each field its own 32-bit word: FIFO, private, the
 * type in word 5. */
static unsigned int flag_attr[8] __attribute__((aligned(8))) =
    { 1, 0x200, 0, 0, 0, 0, 0, 0 };

/* The thread-init blocks that make_thread_param fills for syscall 52. */
static struct cg_thread_param a_param __attribute__((aligned(8)));
static struct cg_thread_param b_param __attribute__((aligned(8)));

struct Record {
    unsigned int b_early;
    unsigned int b_early_rc;
    unsigned int set_rc;
    unsigned int a_after_set;
    unsigned int a_rc;
    unsigned int b_rc;
    unsigned int main_wait_rc;
    unsigned int destroy_rc;
};

struct ProbeResult {
    unsigned int failed_step;
    unsigned int failed_rc;
    struct Record records[CASES];
};

static struct ProbeResult result __attribute__((aligned(128)));

static volatile unsigned int flag_id;
static volatile unsigned int a_done;
static volatile unsigned int a_rc;
static volatile unsigned int b_done;
static volatile unsigned int b_rc;
static unsigned int id_word __attribute__((aligned(8)));
static unsigned long long a_result __attribute__((aligned(8)));
static unsigned long long b_result __attribute__((aligned(8)));
static unsigned long long main_result __attribute__((aligned(8)));

static int __attribute__((noinline)) fail(unsigned int step, int rc)
{
    result.failed_step = step;
    result.failed_rc = (unsigned int)rc;
    cgov_write_frame(&result, sizeof(result));
    return (int)step;
}

#define EA(p) ((unsigned long)(const void *)(p))

static void a_entry(void *arg)
{
    s32 rc;
    (void)arg;
    rc = syscall5_s32(SYS_EVENT_FLAG_WAIT, flag_id, 1, EVENT_OR,
                      EA(&a_result), TIMEOUT_A_US);
    a_rc = (unsigned int)rc;
    a_done = 1;
    syscall1_noreturn(SYS_PPU_THREAD_EXIT, 0);
    for (;;) { }
}

static void b_entry(void *arg)
{
    s32 rc;
    (void)arg;
    rc = syscall5_s32(SYS_EVENT_FLAG_WAIT, flag_id, 2, EVENT_OR,
                      EA(&b_result), TIMEOUT_B_US);
    b_rc = (unsigned int)rc;
    b_done = 1;
    syscall1_noreturn(SYS_PPU_THREAD_EXIT, 0);
    for (;;) { }
}

static int run_case(unsigned int c)
{
    unsigned long long tid_a = 0, tid_b = 0, retval = 0;
    struct Record *rec = &result.records[c];
    s32 rc;

    flag_attr[5] = c == 0 ? TYPE_SINGLE : TYPE_MULTIPLE;
    id_word = 0;
    rc = syscall3_s32(SYS_EVENT_FLAG_CREATE, EA(&id_word), EA(flag_attr), 0);
    if (rc != 0)
        return fail(0x10 * c + 1, rc);
    flag_id = id_word;

    a_done = 0;
    a_rc = NOT_RETURNED;
    b_done = 0;
    b_rc = NOT_RETURNED;

    rc = cgov_ppu_thread_create(&tid_a, make_thread_param(&a_param, (const void *)&a_entry),
                                0, 0, 1000, 0x4000, THREAD_JOINABLE, 0);
    if (rc != 0) {
        (void)syscall1_s32(SYS_EVENT_FLAG_DESTROY, flag_id);
        return fail(0x10 * c + 2, rc);
    }
    (void)syscall1_s32(SYS_TIMER_USLEEP, SETTLE_US);

    rc = cgov_ppu_thread_create(&tid_b, make_thread_param(&b_param, (const void *)&b_entry),
                                0, 0, 1000, 0x4000, THREAD_JOINABLE, 0);
    if (rc != 0) {
        /* Release A, join it and destroy the flag before failing. */
        (void)syscall2_s32(SYS_EVENT_FLAG_SET, flag_id, 1);
        (void)syscall2_s32(SYS_PPU_THREAD_JOIN, tid_a, EA(&retval));
        (void)syscall1_s32(SYS_EVENT_FLAG_DESTROY, flag_id);
        return fail(0x10 * c + 2, rc);
    }
    (void)syscall1_s32(SYS_TIMER_USLEEP, SETTLE_US);
    rec->b_early = b_done;
    rec->b_early_rc = b_done ? b_rc : NOT_RETURNED;

    rec->set_rc = (unsigned int)syscall2_s32(SYS_EVENT_FLAG_SET, flag_id, 3);
    (void)syscall1_s32(SYS_TIMER_USLEEP, SETTLE_US);
    rec->a_after_set = a_done;

    /* Both waits are bounded, so both joins return even when a set
     * woke neither thread. A failed join still destroys the flag. */
    rc = syscall2_s32(SYS_PPU_THREAD_JOIN, tid_a, EA(&retval));
    if (rc == 0)
        rc = syscall2_s32(SYS_PPU_THREAD_JOIN, tid_b, EA(&retval));
    else
        (void)syscall2_s32(SYS_PPU_THREAD_JOIN, tid_b, EA(&retval));
    if (rc != 0) {
        (void)syscall1_s32(SYS_EVENT_FLAG_DESTROY, flag_id);
        return fail(0x10 * c + 3, rc);
    }
    rec->a_rc = a_rc;
    rec->b_rc = b_rc;

    rec->main_wait_rc = (unsigned int)syscall5_s32(SYS_EVENT_FLAG_WAIT, flag_id, 4, EVENT_OR,
                                                  EA(&main_result), TIMEOUT_MAIN_US);
    rec->destroy_rc = (unsigned int)syscall1_s32(SYS_EVENT_FLAG_DESTROY, flag_id);
    return 0;
}

int main(void)
{
    unsigned int c;
    memset(&result, 0, sizeof(result));
    for (c = 0; c < CASES; c++)
        if (run_case(c) != 0)
            return 1;
    cgov_write_frame(&result, sizeof(result));
    return 0;
}
