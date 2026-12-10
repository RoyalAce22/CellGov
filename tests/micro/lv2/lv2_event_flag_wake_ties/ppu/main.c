/* PPU probe: how a SYS_SYNC_PRIORITY event flag orders its waiters when
 * priorities tie, and whether a parked waiter's rank follows the
 * priority its thread has when the set runs.
 *
 * Every waiter waits for one bit with OR | CLEAR (clear the requested
 * bits), so each set wakes exactly one waiter. A waiter records the
 * order in which it returned by claiming the next receipt slot.
 * The main thread runs at 1001; a lower number is a higher priority.
 *
 * Class A (ties): four waiters park in the order 0, 1, 2, 3 at
 * priorities 1000, 1002, 1000, 1000. Four sets wake them. A flag that
 * ranks by priority and breaks a tie by park order wakes 0, 2, 3, 1.
 *
 * Class B (re-rank): three waiters park in the order 0, 1, 2 at
 * priorities 1000, 1002, 998, which is the order 2, 0, 1 by priority.
 * Each parked waiter is then moved with sc 47 to 1004, 996 and 1000.
 * Three sets wake them. A flag that ranks by the priority at the time
 * of the set wakes 1, 2, 0; a flag that ranked at park time wakes
 * 2, 0, 1; a park-order flag wakes 0, 1, 2.
 *
 * Result layout (48 big-endian u32 words, 192 bytes; a word a run did
 * not reach stays 0):
 *   w0       step that failed (0 = none; 1 = a create, 2 = a thread
 *            create, 3 = a join), w1 its return code
 *   w2       class A flag create rc
 *   w3-w6    class A thread create rc, waiters 0..3
 *   w7-w10   class A set rc, sets 0..3
 *   w11-w14  class A receipts: the waiter (k + 1) that returned i-th
 *   w15-w18  class A wait rc, waiters 0..3
 *   w19-w22  class A join rc, waiters 0..3
 *   w23      class A flag destroy rc
 *   w24      class B flag create rc
 *   w25-w27  class B thread create rc, waiters 0..2
 *   w28-w30  class B sc 47 rc, waiters 0..2
 *   w31-w33  class B sc 48 priority read back, waiters 0..2
 *   w34-w36  class B set rc, sets 0..2
 *   w37-w39  class B receipts
 *   w40-w42  class B wait rc, waiters 0..2
 *   w43-w45  class B join rc, waiters 0..2
 *   w46      class B flag destroy rc
 *   w47      0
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

static struct cg_thread_param params[7] __attribute__((aligned(8)));

static unsigned int result[48] __attribute__((aligned(128)));
static unsigned int flag_a __attribute__((aligned(8)));
static unsigned int flag_b __attribute__((aligned(8)));
static unsigned long long tids[7];
static volatile unsigned long long out_word[7] __attribute__((aligned(8)));
static volatile unsigned int wait_rc[7];
static volatile unsigned int recv_a, recv_b;
static volatile unsigned int recv_a_slot[4], recv_b_slot[3];
static int prio_read[3] __attribute__((aligned(8)));

#define EA(p) ((unsigned long)(const void *)(p))

static int __attribute__((noinline)) fail(unsigned int step, int rc)
{
    result[0] = step;
    result[1] = (unsigned int)rc;
    cgov_write_frame(result, sizeof(result));
    return (int)step;
}

/* Worker k of class A (index k) or class B (index 4 + k). */
static void waiter(void *arg)
{
    unsigned int n = (unsigned int)(unsigned long)arg;
    unsigned int flag = n < 4 ? flag_a : flag_b;
    unsigned int idx;
    s32 rc;

    out_word[n] = 0xFFFFFFFFFFFFFFFFULL;
    rc = syscall5_s32(SYS_EVENT_FLAG_WAIT, flag, BIT, MODE_OR | MODE_CLEAR_REQ,
                      EA(&out_word[n]), TIMEOUT_US);
    wait_rc[n] = (unsigned int)rc;
    if (n < 4) {
        idx = __sync_fetch_and_add(&recv_a, 1u);
        if (idx < 4)
            recv_a_slot[idx] = n + 1;
    } else {
        idx = __sync_fetch_and_add(&recv_b, 1u);
        if (idx < 3)
            recv_b_slot[idx] = n - 4 + 1;
    }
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
    static const unsigned long long prio_a[4] = { 1000, 1002, 1000, 1000 };
    static const unsigned long long prio_b[3] = { 1000, 1002, 998 };
    static const unsigned long long move_b[3] = { 1004, 996, 1000 };
    unsigned long long retval = 0;
    unsigned int k;
    s32 rc;

    memset(result, 0, sizeof(result));

    /* ---- Class A: ties ------------------------------------------- */
    rc = syscall3_s32(SYS_EVENT_FLAG_CREATE, EA(&flag_a), EA(flag_attr), 0);
    result[2] = (unsigned int)rc;
    if (rc != 0)
        return fail(1, rc);
    for (k = 0; k < 4; k++) {
        rc = spawn(k, prio_a[k]);
        result[3 + k] = (unsigned int)rc;
        if (rc != 0)
            return fail(2, rc);
        settle();                         /* waiter k parks */
    }
    for (k = 0; k < 4; k++) {
        result[7 + k] = (unsigned int)syscall2_s32(SYS_EVENT_FLAG_SET, flag_a, BIT);
        settle();
    }
    for (k = 0; k < 4; k++) {
        result[11 + k] = recv_a_slot[k];
        result[15 + k] = wait_rc[k];
    }
    for (k = 0; k < 4; k++) {
        rc = syscall2_s32(SYS_PPU_THREAD_JOIN, tids[k], EA(&retval));
        result[19 + k] = (unsigned int)rc;
        if (rc != 0)
            return fail(3, rc);
    }
    result[23] = (unsigned int)syscall1_s32(SYS_EVENT_FLAG_DESTROY, flag_a);

    /* ---- Class B: re-rank a parked waiter ------------------------ */
    rc = syscall3_s32(SYS_EVENT_FLAG_CREATE, EA(&flag_b), EA(flag_attr), 0);
    result[24] = (unsigned int)rc;
    if (rc != 0)
        return fail(1, rc);
    for (k = 0; k < 3; k++) {
        rc = spawn(4 + k, prio_b[k]);
        result[25 + k] = (unsigned int)rc;
        if (rc != 0)
            return fail(2, rc);
        settle();
    }
    for (k = 0; k < 3; k++) {
        result[28 + k] = (unsigned int)syscall2_s32(SYS_PPU_THREAD_SET_PRIORITY,
                                                    tids[4 + k], move_b[k]);
        prio_read[k] = 0x5A5A5A5A;
        (void)syscall2_s32(SYS_PPU_THREAD_GET_PRIORITY, tids[4 + k], EA(&prio_read[k]));
        result[31 + k] = (unsigned int)prio_read[k];
    }
    for (k = 0; k < 3; k++) {
        result[34 + k] = (unsigned int)syscall2_s32(SYS_EVENT_FLAG_SET, flag_b, BIT);
        settle();
    }
    for (k = 0; k < 3; k++) {
        result[37 + k] = recv_b_slot[k];
        result[40 + k] = wait_rc[4 + k];
    }
    for (k = 0; k < 3; k++) {
        rc = syscall2_s32(SYS_PPU_THREAD_JOIN, tids[4 + k], EA(&retval));
        result[43 + k] = (unsigned int)rc;
        if (rc != 0)
            return fail(3, rc);
    }
    result[46] = (unsigned int)syscall1_s32(SYS_EVENT_FLAG_DESTROY, flag_b);

    cgov_write_frame(result, sizeof(result));
    return 0;
}
