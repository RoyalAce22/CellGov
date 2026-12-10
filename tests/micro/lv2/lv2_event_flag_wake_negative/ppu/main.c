/* PPU probe: where a SYS_SYNC_PRIORITY event flag ranks a parked waiter
 * whose thread priority is negative.
 *
 * Every waiter waits for one bit with OR | CLEAR (clear the requested
 * bits), so each set wakes exactly one waiter. A waiter records the
 * order in which it returned by claiming the next receipt slot.
 * The main thread runs at 1001; a lower number is a higher priority.
 *
 * Three waiters park in the order 0, 1, 2 at priorities 1002, 998 and
 * 1000. Waiter 0 is then moved with sc 47 to -1 and waiter 2 to -5;
 * waiter 1 stays at 998. Three sets wake them. A flag that ranks a
 * negative priority as the most urgent wakes 2, 0, 1. A flag that reads
 * the priority as unsigned wakes 1, 2, 0. A park-order flag wakes
 * 0, 1, 2.
 *
 * Result layout (26 big-endian u32 words, 104 bytes; a word a run did
 * not reach stays 0):
 *   w0       step that failed (0 = none; 1 = create, 2 = a thread
 *            create, 3 = a join), w1 its return code
 *   w2       flag create rc
 *   w3-w5    thread create rc, waiters 0..2
 *   w6-w8    sc 47 rc, waiters 0..2 (waiter 1 is not moved: 0)
 *   w9-w11   sc 48 priority read back, waiters 0..2
 *   w12-w14  set rc, sets 0..2
 *   w15-w17  receipts: the waiter (k + 1) that returned i-th
 *   w18-w20  wait rc, waiters 0..2
 *   w21-w23  join rc, waiters 0..2
 *   w24      flag destroy rc, w25 0
 */

#include <string.h>

#include <sys/process.h>
#include <sys/thread.h>
#include <sys/tty.h>

#include "cgov_lv2.h"
#include "cgov_out.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define MODE_OR         0x02
#define MODE_CLEAR_REQ  0x10

#define BIT        8ULL
#define TIMEOUT_US 1000000u
#define SETTLE_US  20000u
#define STACK      0x4000

/* Priority protocol, private, key 0, flags 0, any number of waiters. */
static const unsigned int flag_attr[8] __attribute__((aligned(8))) =
    { 2, 0x200, 0, 0, 0, 0x20000, 0, 0 };

static struct cg_thread_param params[3] __attribute__((aligned(8)));

static unsigned int result[26] __attribute__((aligned(128)));
static unsigned int flag_id __attribute__((aligned(8)));
static unsigned long long tids[3];
static volatile unsigned long long out_word[3] __attribute__((aligned(8)));
static volatile unsigned int wait_rc[3];
static volatile unsigned int recv_count;
static volatile unsigned int recv_slot[3];
static int prio_read[3] __attribute__((aligned(8)));

#define EA(p) ((unsigned long)(const void *)(p))

static int __attribute__((noinline)) fail(unsigned int step, int rc)
{
    result[0] = step;
    result[1] = (unsigned int)rc;
    cgov_write_frame(result, sizeof(result));
    return (int)step;
}

static void waiter(void *arg)
{
    unsigned int n = (unsigned int)(unsigned long)arg;
    unsigned int idx;
    s32 rc;

    out_word[n] = 0xFFFFFFFFFFFFFFFFULL;
    rc = syscall5_s32(SYS_EVENT_FLAG_WAIT, flag_id, BIT, MODE_OR | MODE_CLEAR_REQ,
                      EA(&out_word[n]), TIMEOUT_US);
    wait_rc[n] = (unsigned int)rc;
    idx = __sync_fetch_and_add(&recv_count, 1u);
    if (idx < 3)
        recv_slot[idx] = n + 1;
    syscall1_noreturn(SYS_PPU_THREAD_EXIT, 0);
    for (;;) { }
}

static s32 spawn(unsigned int n, unsigned long long prio)
{
    return cgov_ppu_thread_create(&tids[n], make_thread_param(&params[n], (const void *)&waiter),
                                  n, 0, prio, STACK, THREAD_JOINABLE, 0);
}

static void settle(void)
{
    (void)syscall1_s32(SYS_TIMER_USLEEP, SETTLE_US);
}

int main(void)
{
    static const unsigned long long prio_start[3] = { 1002, 998, 1000 };
    static const long long prio_move[3] = { -1, 0, -5 };   /* 0: not moved */
    unsigned long long retval = 0;
    unsigned int k;
    s32 rc;

    memset(result, 0, sizeof(result));

    rc = syscall3_s32(SYS_EVENT_FLAG_CREATE, EA(&flag_id), EA(flag_attr), 0);
    result[2] = (unsigned int)rc;
    if (rc != 0)
        return fail(1, rc);
    for (k = 0; k < 3; k++) {
        rc = spawn(k, prio_start[k]);
        result[3 + k] = (unsigned int)rc;
        if (rc != 0)
            return fail(2, rc);
        settle();                         /* waiter k parks */
    }
    for (k = 0; k < 3; k++) {
        if (prio_move[k] != 0)
            result[6 + k] = (unsigned int)syscall2_s32(SYS_PPU_THREAD_SET_PRIORITY,
                                                       tids[k], (u64)prio_move[k]);
        prio_read[k] = 0x5A5A5A5A;
        (void)syscall2_s32(SYS_PPU_THREAD_GET_PRIORITY, tids[k], EA(&prio_read[k]));
        result[9 + k] = (unsigned int)prio_read[k];
    }
    for (k = 0; k < 3; k++) {
        result[12 + k] = (unsigned int)syscall2_s32(SYS_EVENT_FLAG_SET, flag_id, BIT);
        settle();
    }
    for (k = 0; k < 3; k++) {
        result[15 + k] = recv_slot[k];
        result[18 + k] = wait_rc[k];
    }
    for (k = 0; k < 3; k++) {
        rc = syscall2_s32(SYS_PPU_THREAD_JOIN, tids[k], EA(&retval));
        result[21 + k] = (unsigned int)rc;
        if (rc != 0)
            return fail(3, rc);
    }
    result[24] = (unsigned int)syscall1_s32(SYS_EVENT_FLAG_DESTROY, flag_id);

    cgov_write_frame(result, sizeof(result));
    return 0;
}
