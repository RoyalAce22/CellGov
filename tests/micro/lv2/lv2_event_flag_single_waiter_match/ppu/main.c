/* PPU probe: what a wait answers on a single-waiter event flag that a
 * thread is already parked on, for a pattern the flag does not hold and
 * for a pattern it holds, and what each answer stores through the
 * result pointer.
 *
 *   1. Create the flag, type 0x10000 (single waiter), initial value 0,
 *      FIFO, private to the process.
 *   2. Start waiter A, at a higher priority than main. It waits for
 *      bit 4 (OR) with a 1 s timeout. Main sleeps 20 ms, which parks A.
 *   3. Main sets bit 2 (A's pattern is bit 4, so A stays parked) and
 *      sleeps 20 ms.
 *   4. Main waits for bit 1 (OR), 20 ms timeout, its result word set to
 *      a sentinel first: the flag holds bit 2 only, no match.
 *   5. Main waits for bit 2 (OR), 20 ms timeout, its result word set to
 *      a sentinel first: the flag holds it, a match.
 *   6. Main reads whether A has returned, sets bit 4, sleeps 20 ms and
 *      reads A's return code, then joins A and destroys the flag.
 *
 * Payload layout (14 big-endian u32 words, 56 bytes):
 *   +0  u32 step that failed (0 = none; 1 = the create, 2 = the thread
 *       create, 3 = the join)
 *   +4  u32 that step's return code
 *   +8  u32 the first set's return code
 *   +12 u32 1 when A had returned after the first set, else 0
 *   +16 u32 return code of the wait for bit 1 (no match)
 *   +20 u64 the result word after that wait; the sentinel when the
 *       wait stored nothing
 *   +28 u32 return code of the wait for bit 2 (match)
 *   +32 u64 the result word after that wait
 *   +40 u32 1 when A had returned after both waits, else 0
 *   +44 u32 the second set's return code
 *   +48 u32 A's return code (0xFFFFFFFF when A had not returned)
 *   +52 u32 the destroy's return code
 */

#include <string.h>

#include <sys/process.h>
#include <sys/thread.h>
#include <sys/tty.h>

#include "cgov_lv2.h"
#include "cgov_out.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define TIMEOUT_A_US    1000000u
#define TIMEOUT_MAIN_US   20000u
#define SETTLE_US         20000u
#define EVENT_OR        0x02
#define TYPE_SINGLE     0x10000u
#define NOT_RETURNED    0xFFFFFFFFu
#define SENTINEL        0xA5A5A5A5A5A5A5A5ull

/* Attribute block, each field its own 32-bit word: FIFO, private, the
 * type in word 5. */
static unsigned int flag_attr[8] __attribute__((aligned(8))) =
    { 1, 0x200, 0, 0, 0, TYPE_SINGLE, 0, 0 };

static struct cg_thread_param a_param __attribute__((aligned(8)));

struct ProbeResult {
    unsigned int failed_step;
    unsigned int failed_rc;
    unsigned int first_set_rc;
    unsigned int a_after_first_set;
    unsigned int nomatch_rc;
    unsigned int nomatch_stored_hi;
    unsigned int nomatch_stored_lo;
    unsigned int match_rc;
    unsigned int match_stored_hi;
    unsigned int match_stored_lo;
    unsigned int a_after_waits;
    unsigned int second_set_rc;
    unsigned int a_rc;
    unsigned int destroy_rc;
};

static struct ProbeResult result __attribute__((aligned(128)));

static volatile unsigned int flag_id;
static volatile unsigned int a_done;
static volatile unsigned int a_rc;
static unsigned int id_word __attribute__((aligned(8)));
static unsigned long long a_result __attribute__((aligned(8)));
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
    rc = syscall5_s32(SYS_EVENT_FLAG_WAIT, flag_id, 4, EVENT_OR,
                      EA(&a_result), TIMEOUT_A_US);
    a_rc = (unsigned int)rc;
    a_done = 1;
    syscall1_noreturn(SYS_PPU_THREAD_EXIT, 0);
    for (;;) { }
}

/* One timed wait by main with the result word set to the sentinel
 * first; returns the return code and fills the result word's two
 * halves. */
static unsigned int main_wait(unsigned long long bits, unsigned int *hi,
                              unsigned int *lo)
{
    s32 rc;
    main_result = SENTINEL;
    rc = syscall5_s32(SYS_EVENT_FLAG_WAIT, flag_id, bits, EVENT_OR,
                      EA(&main_result), TIMEOUT_MAIN_US);
    *hi = (unsigned int)(main_result >> 32);
    *lo = (unsigned int)main_result;
    return (unsigned int)rc;
}

int main(void)
{
    unsigned long long tid_a = 0, retval = 0;
    s32 rc;

    memset(&result, 0, sizeof(result));

    rc = syscall3_s32(SYS_EVENT_FLAG_CREATE, EA(&id_word), EA(flag_attr), 0);
    if (rc != 0)
        return fail(1, rc);
    flag_id = id_word;

    a_done = 0;
    a_rc = NOT_RETURNED;

    rc = cgov_ppu_thread_create(&tid_a, make_thread_param(&a_param, (const void *)&a_entry),
                                0, 0, 1000, 0x4000, THREAD_JOINABLE, 0);
    if (rc != 0) {
        (void)syscall1_s32(SYS_EVENT_FLAG_DESTROY, flag_id);
        return fail(2, rc);
    }
    (void)syscall1_s32(SYS_TIMER_USLEEP, SETTLE_US);

    result.first_set_rc = (unsigned int)syscall2_s32(SYS_EVENT_FLAG_SET, flag_id, 2);
    (void)syscall1_s32(SYS_TIMER_USLEEP, SETTLE_US);
    result.a_after_first_set = a_done;

    result.nomatch_rc = main_wait(1, &result.nomatch_stored_hi, &result.nomatch_stored_lo);
    result.match_rc = main_wait(2, &result.match_stored_hi, &result.match_stored_lo);
    result.a_after_waits = a_done;

    result.second_set_rc = (unsigned int)syscall2_s32(SYS_EVENT_FLAG_SET, flag_id, 4);
    (void)syscall1_s32(SYS_TIMER_USLEEP, SETTLE_US);
    result.a_rc = a_rc;

    /* A's wait is bounded, so the join returns even when the set woke
     * nothing. A failed join still destroys the flag. */
    rc = syscall2_s32(SYS_PPU_THREAD_JOIN, tid_a, EA(&retval));
    if (rc != 0) {
        (void)syscall1_s32(SYS_EVENT_FLAG_DESTROY, flag_id);
        return fail(3, rc);
    }
    result.destroy_rc = (unsigned int)syscall1_s32(SYS_EVENT_FLAG_DESTROY, flag_id);
    cgov_write_frame(&result, sizeof(result));
    return 0;
}
