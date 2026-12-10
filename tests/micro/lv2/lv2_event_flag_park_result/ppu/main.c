/* PPU probe: the result word of an event flag wait while the waiter
 * is parked, read from a second thread.
 *
 * Steps:
 *   1. sc 82 creates a flag (initial bits 0, any number of waiters).
 *   2. Main fills the waiter's result word with a sentinel
 *      (0xFFFFFFFFFFFFFFFF). The waiter starts at a higher priority
 *      than main and parks: sc 85 bits 1, mode OR, 200 ms timeout.
 *      Main sleeps 20 ms.
 *   3. Main reads the result word and the waiter's done flag.
 *   4. Main sets 1 (sc 87), joins the waiter, and destroys the flag.
 *
 * Payload layout (11 big-endian u32 words, 44 bytes):
 *   0  step that failed (0 = none; 1 = create, 2 = thread create,
 *      3 = join)
 *   1  that step's return code
 *   2,3  result word while the waiter is parked (high, low)
 *   4  1 when the waiter had returned before the read
 *   5  set rc
 *   6  waiter's return code
 *   7,8  result word after the wake (high, low)
 *   9  destroy rc
 *   10 1 when the waiter started (its first store ran)
 */

#include <string.h>

#include <sys/process.h>
#include <sys/thread.h>
#include <sys/tty.h>

#include "cgov_lv2.h"
#include "cgov_out.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define MODE_OR 0x02

#define TIMEOUT_US 200000u
#define SETTLE_US  20000u

/* FIFO, private, key 0, flags 0, any number of waiters. */
static const unsigned int flag_attr[8] __attribute__((aligned(8))) =
    { 1, 0x200, 0, 0, 0, 0x20000, 0, 0 };

/* The thread-init block that make_thread_param fills for syscall 52. */
static struct cg_thread_param param_w __attribute__((aligned(8)));

static unsigned int result[11] __attribute__((aligned(128)));
static unsigned int flag_id __attribute__((aligned(8)));
static volatile unsigned int started_w, done_w, rc_w;
static volatile unsigned long long out_w __attribute__((aligned(8)));

static int __attribute__((noinline)) fail(unsigned int step, int rc)
{
    result[0] = step;
    result[1] = (unsigned int)rc;
    cgov_write_frame(result, sizeof(result));
    return (int)step;
}

#define EA(p) ((unsigned long)(const void *)(p))

static void waiter(void *arg)
{
    (void)arg;
    started_w = 1;
    rc_w = (unsigned int)syscall5_s32(SYS_EVENT_FLAG_WAIT, flag_id, 1, MODE_OR,
                                      EA(&out_w), TIMEOUT_US);
    done_w = 1;
    syscall1_noreturn(SYS_PPU_THREAD_EXIT, 0);
    for (;;) { }
}

int main(void)
{
    unsigned long long tid_w = 0, retval = 0;
    unsigned long long v;
    s32 rc;

    memset(result, 0, sizeof(result));
    rc = syscall3_s32(SYS_EVENT_FLAG_CREATE, EA(&flag_id), EA(flag_attr), 0);
    if (rc != 0)
        return fail(1, rc);

    out_w = 0xFFFFFFFFFFFFFFFFULL;
    rc = cgov_ppu_thread_create(&tid_w, make_thread_param(&param_w, (const void *)&waiter),
                                0, 0, 1000, 0x4000, THREAD_JOINABLE, 0);
    if (rc != 0)
        return fail(2, rc);
    (void)syscall1_s32(SYS_TIMER_USLEEP, SETTLE_US);

    v = out_w;
    result[2] = (unsigned int)(v >> 32);
    result[3] = (unsigned int)v;
    result[4] = done_w;
    result[10] = started_w;

    result[5] = (unsigned int)syscall2_s32(SYS_EVENT_FLAG_SET, flag_id, 1);
    if (syscall2_s32(SYS_PPU_THREAD_JOIN, tid_w, EA(&retval)) != 0)
        return fail(3, 0);
    result[6] = rc_w;
    v = out_w;
    result[7] = (unsigned int)(v >> 32);
    result[8] = (unsigned int)v;
    result[9] = (unsigned int)syscall1_s32(SYS_EVENT_FLAG_DESTROY, flag_id);

    cgov_write_frame(result, sizeof(result));
    return 0;
}
