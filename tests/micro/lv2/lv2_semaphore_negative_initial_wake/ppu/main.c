/* PPU probe: does a post wake a parked waiter on a semaphore whose
 * count is negative, and what count does it leave.
 *
 * sys_semaphore_create (90) with initial -1 and maximum 4 answers 0 on
 * the console and get_value reads -1 back (the capture of
 * lv2_semaphore_negative_initial). This probe parks a second thread in
 * a wait on such a semaphore and posts 1 twice. Either the first post
 * wakes the waiter and the count stays -1, or it raises the count
 * toward 0 and the waiter stays parked until a later post.
 *
 * The primordial thread makes every create, post and get_value. The
 * waiter thread, created joinable at a higher priority, only waits with
 * a 2 s timeout, records its own answer and a returned flag, and exits.
 * The primordial thread sleeps 100 ms after the start so the waiter has
 * parked, and 100 ms after each post before it reads. If the waiter is
 * still parked after both recorded posts, up to 8 more posts of 1 end
 * it (counted in the frame); the 2 s timeout ends it regardless. The
 * waiter is joined and the semaphore destroyed before the frame goes
 * out.
 *
 * Payload layout: manifest.toml.
 */

#include <string.h>

#include <sys/process.h>
#include <lv2/thread.h>

#include "cgov_out.h"
#include "cgov_lv2.h"
#include "cgov_ppu.h"

#define MAIN_PRIO   1001
#define CHILD_PRIO  1000

SYS_PROCESS_PARAM(MAIN_PRIO, 0x10000)

#define STACK_SIZE    0x4000
#define JOINABLE      1
#define PARK_US       100000u
#define WAKE_US       100000u
#define WAIT_US       2000000u
#define MAX_EXTRA     8

#define SLOT_FILL     0x5C1F5C1Fu
#define PENDING       0x50454E44u
#define VALUE_FILL    0xA5A5A5A5u
#define WORDS         24

#define W_FAILED_STEP   0
#define W_FAILED_RC     1
#define W_CREATE        2
#define W_ID_WRITTEN    3
#define W_START         4
#define W_GV0_RC        5
#define W_GV0_VAL       6
#define W_FLAG0         7
#define W_POST1         8
#define W_FLAG1         9
#define W_WAITRC1       10
#define W_GV1_RC        11
#define W_GV1_VAL       12
#define W_POST2         13
#define W_FLAG2         14
#define W_WAITRC2       15
#define W_GV2_RC        16
#define W_GV2_VAL       17
#define W_EXTRA         18
#define W_JOIN          19
#define W_WAITRC3       20
#define W_GV3_RC        21
#define W_GV3_VAL       22
#define W_DESTROY       23

/* The 32-byte semaphore attribute block: protocol (u32) at 0, pshared
 * (u32) at 4, ipc_key (u64) at 8, flags (u32) at 16, a pad word at 20
 * and an 8-byte name at 24. Protocol 1 is FIFO; pshared 0x200 keeps
 * the semaphore private to this process. Initialized data, so the
 * compiler builds no doubleword from shifted halves. */
static const struct {
    unsigned int protocol;
    unsigned int pshared;
    unsigned long long ipc_key;
    unsigned int flags;
    unsigned int pad;
    char name[8];
} sem_attr __attribute__((aligned(8))) = { 1, 0x200, 0, 0, 0, "" };

static volatile unsigned int result_buf[WORDS] __attribute__((aligned(128)));
static volatile unsigned int sem_id __attribute__((aligned(8)));
static volatile int value_out __attribute__((aligned(8)));

static unsigned long long w_tid;
static volatile unsigned int w_live;
static volatile unsigned int w_returned;
static volatile int w_rc;
static struct cg_thread_param w_param __attribute__((aligned(8)));
static unsigned long long join_value;
static unsigned int extra_posts;

static void rec(unsigned slot, unsigned int value)
{
    result_buf[slot] = value;
}

static void nap(u64 usec)
{
    (void)syscall1_s32(SYS_TIMER_USLEEP, usec);
}

static s32 sem_post(int count)
{
    return syscall2_s32(SYS_SEMAPHORE_POST, sem_id, (u64)(s64)count);
}

static void rec_get_value(unsigned rc_slot, unsigned val_slot)
{
    s32 rc;

    value_out = (int)VALUE_FILL;
    __sync_synchronize();
    rc = syscall2_s32(SYS_SEMAPHORE_GET_VALUE, sem_id,
                      (u64)(unsigned long)&value_out);
    rec(rc_slot, (unsigned int)rc);
    rec(val_slot, (unsigned int)value_out);
}

static void rec_waiter(unsigned flag_slot, unsigned rc_slot)
{
    rec(flag_slot, w_returned ? 1u : 0u);
    rec(rc_slot, w_returned ? (unsigned int)w_rc : PENDING);
}

static void waiter_body(u64 arg)
{
    s32 rc;

    (void)arg;
    rc = syscall2_s32(SYS_SEMAPHORE_WAIT, sem_id, WAIT_US);
    w_rc = (int)rc;
    __sync_synchronize();
    w_returned = 1u;
    __sync_synchronize();
    syscall1_noreturn(SYS_PPU_THREAD_EXIT, 0);
    for (;;) { }
}

static void finish(unsigned int step, s32 rc)
{
    rec(W_FAILED_STEP, step);
    rec(W_FAILED_RC, (unsigned int)rc);
    cgov_write_frame((const void *)result_buf, sizeof(result_buf));
}

static int fail(unsigned int step, s32 rc)
{
    unsigned k;

    for (k = 0; k < MAX_EXTRA && w_live && !w_returned; k++) {
        (void)sem_post(1);
        nap(WAKE_US);
    }
    if (w_live)
        (void)syscall2_s32(SYS_PPU_THREAD_JOIN, w_tid,
                           (u64)(unsigned long)&join_value);
    (void)syscall1_s32(SYS_SEMAPHORE_DESTROY, sem_id);
    finish(step, rc);
    return (int)step;
}

int main(void)
{
    unsigned i;
    unsigned k;
    s32 ret;

    for (i = 0; i < WORDS; i++)
        result_buf[i] = SLOT_FILL;

    sem_id = VALUE_FILL;
    ret = syscall4_s32(SYS_SEMAPHORE_CREATE, (u64)(unsigned long)&sem_id,
                       (u64)(unsigned long)&sem_attr, (u64)(s64)-1,
                       (u64)(s64)4);
    rec(W_CREATE, (unsigned int)ret);
    rec(W_ID_WRITTEN, sem_id != VALUE_FILL);
    if (ret != 0)
        return fail(1, ret);

    w_returned = 0;
    w_rc = 0;
    __sync_synchronize();
    ret = cgov_ppu_thread_create(&w_tid,
                                 (u64)make_thread_param(&w_param,
                                                        (const void *)&waiter_body),
                                 0, 0, CHILD_PRIO, STACK_SIZE, JOINABLE, 0);
    rec(W_START, (unsigned int)ret);
    if (ret != 0)
        return fail(2, ret);
    w_live = 1;
    nap(PARK_US);

    rec_get_value(W_GV0_RC, W_GV0_VAL);
    rec(W_FLAG0, w_returned ? 1u : 0u);

    rec(W_POST1, (unsigned int)sem_post(1));
    nap(WAKE_US);
    rec_waiter(W_FLAG1, W_WAITRC1);
    rec_get_value(W_GV1_RC, W_GV1_VAL);

    rec(W_POST2, (unsigned int)sem_post(1));
    nap(WAKE_US);
    rec_waiter(W_FLAG2, W_WAITRC2);
    rec_get_value(W_GV2_RC, W_GV2_VAL);

    for (k = 0; k < MAX_EXTRA && !w_returned; k++) {
        (void)sem_post(1);
        extra_posts++;
        nap(WAKE_US);
    }
    rec(W_EXTRA, extra_posts);

    ret = syscall2_s32(SYS_PPU_THREAD_JOIN, w_tid,
                       (u64)(unsigned long)&join_value);
    rec(W_JOIN, (unsigned int)ret);
    if (ret == 0)
        w_live = 0;
    rec(W_WAITRC3, w_returned ? (unsigned int)w_rc : PENDING);
    rec_get_value(W_GV3_RC, W_GV3_VAL);
    rec(W_DESTROY, (unsigned int)syscall1_s32(SYS_SEMAPHORE_DESTROY, sem_id));

    finish(0, 0);
    return 0;
}
