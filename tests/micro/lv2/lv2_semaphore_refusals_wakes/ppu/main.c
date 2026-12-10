/* PPU program: the LV2 counting semaphore, three behaviours no
 * committed console capture has watched.
 *
 *   1. which initial and maximum counts sys_semaphore_create (90)
 *      refuses, and whether a refused create still writes the id word;
 *   2. what post (94), wait (92), trywait (93), get_value (114) and
 *      destroy (91) answer for an id that names no live semaphore --
 *      id 0 and a stale id, the id of a semaphore this run created and
 *      destroyed -- and, for a post whose count is also bad, which
 *      check answers first;
 *   3. how a post moves parked waiters: how many it wakes, which ones
 *      (protocol 1 is FIFO, so the wake order shows the park order),
 *      what is left in the count, and what a post that would carry the
 *      count past its maximum does while threads are parked.
 *
 * The primordial thread runs every class and makes every create,
 * destroy, post and get_value. A waiter thread, created joinable, only
 * parks in wait on its class's semaphore, writes its own wait answer
 * and its returned flag into its own slots, and exits. Waiters are
 * started one at a time with a sleep after each start, so the park
 * order is the start order; after every post the primordial thread
 * sleeps long enough for each woken waiter to reach its exit before it
 * reads the returned flags and the count. Every waiter is released and
 * joined, and every semaphore destroyed, before the frame goes out.
 *
 * The result layout is ppu/layout.h, which the host self-check
 * host_check.c and the comment above [observe] in manifest.toml share.
 * Every slot is preset to SEMW_SENTINEL; the count of data slots that
 * still hold it goes into the frame as sentinel_count, and a healthy
 * run leaves it 0. A call this run deliberately skips records
 * SEMW_NOT_CALLED, a wait answer read while its waiter is still parked
 * records SEMW_PENDING, and a kernel output word the kernel left alone
 * records its own preset SEMW_PRESET, so no written slot can carry the
 * frame sentinel.
 *
 * Every constant here is 32 bits or smaller (the longest is the 20 s
 * waiter timeout, 20000000 = 0x01312D00), so no 64-bit constant is
 * built from a shift of 16: the sign-extended counts a semaphore call
 * takes come from extsw of a 32-bit value, and -1 as a doubleword is
 * one li.
 */

#include <sys/process.h>
#include <lv2/thread.h>

#include "cgov_out.h"
#include "cgov_lv2.h"
#include "cgov_ppu.h"

#include "layout.h"

/* The waiters are created at a higher priority than the primordial
 * thread, so a started waiter reaches its wait at once and a woken one
 * runs to its exit. */
#define SEMW_MAIN_PRIO   1001
#define SEMW_CHILD_PRIO  1000

SYS_PROCESS_PARAM(SEMW_MAIN_PRIO, 0x10000)

#define SEMW_STACK_SIZE  0x4000
#define SEMW_JOINABLE    1

#define SEMW_PARK_US     100000u   /* after starting a waiter */
#define SEMW_WAKE_US     100000u   /* after a post, before the reads */
#define SEMW_SHORT_US    1000u     /* the short timeout of a dead-id wait */
#define SEMW_LONG_US     20000000u /* longer than the whole run */
#define SEMW_MAX_WAITERS 3
#define SEMW_MAX_SEMS    8
#define SEMW_MAX_EXTRA   8         /* bound on the safety release posts */

/* The 32-byte semaphore attribute block: protocol (u32) at 0, pshared
 * (u32) at 4, ipc_key (u64) at 8, flags (u32) at 16, a pad word at 20
 * and an 8-byte name at 24. Protocol 1 wakes parked waiters in park
 * order; pshared 0x200 is not process shared. */
#define SEMW_PROTOCOL_FIFO  1
#define SEMW_PSHARED_LOCAL  0x200

struct semw_attr {
    unsigned int protocol;
    unsigned int pshared;
    unsigned long long ipc_key;
    unsigned int flags;
    unsigned int pad;
    char name[8];
};

/* The block is initialized memory, never built at run time. Setting
 * protocol and pshared from main let the compiler merge the two u32
 * stores into one doubleword store of 0x0000000100000200, which it
 * builds with lis, sldi 16 and ori -- the sldi 16 the console's ELF
 * keeps and the reference ELF has rewritten to slwi. An initialized
 * block has no such code: the linker lays the 32 bytes out. */
static const struct semw_attr attr __attribute__((aligned(8))) = {
    SEMW_PROTOCOL_FIFO,      /* protocol: wake parked waiters in park order */
    SEMW_PSHARED_LOCAL,      /* pshared: not process shared */
    0,                       /* ipc_key */
    0,                       /* flags */
    0,                       /* pad */
    { 0, 0, 0, 0, 0, 0, 0, 0 }   /* name */
};

static volatile unsigned int result_buf[SEMW_RESULT_WORDS] __attribute__((aligned(128)));

/* The output words of the calls that write one. Each call presets its
 * word, so "the kernel left it alone" is visible in the slot. */
static volatile unsigned int id_out;
static volatile int gv_out;

/* Kernel objects this run holds, so the failure path can let every
 * waiter go and destroy every semaphore. */
static unsigned int live_sem[SEMW_MAX_SEMS];
static unsigned int n_live_sem;
static unsigned long long w_tid[SEMW_MAX_WAITERS];
static volatile unsigned int w_live[SEMW_MAX_WAITERS];

/* The waiter state the primordial thread reads between posts. */
static volatile unsigned int w_returned[SEMW_MAX_WAITERS];
static volatile int w_rc[SEMW_MAX_WAITERS];
static volatile unsigned int cur_sem;
static volatile unsigned long long cur_timeout[SEMW_MAX_WAITERS];
static volatile unsigned int cur_own_flag[SEMW_MAX_WAITERS];
static volatile unsigned int cur_own_rc[SEMW_MAX_WAITERS];

static unsigned int extra_posts;

static struct cg_thread_param w_param[SEMW_MAX_WAITERS] __attribute__((aligned(8)));
static unsigned long long join_value;

/* ---- the calls under test --------------------------------------- */

/* Both counts are signed 32-bit values passed sign-extended in their
 * 64-bit register. */
static s32 sem_create(volatile unsigned int *idp, int initial, int maximum)
{
    return syscall4_s32(SYS_SEMAPHORE_CREATE,
                        (u64)(unsigned long)idp,
                        (u64)(unsigned long)&attr,
                        (u64)(s64)initial,
                        (u64)(s64)maximum);
}

static s32 sem_destroy(unsigned int id)
{
    return syscall1_s32(SYS_SEMAPHORE_DESTROY, (u64)id);
}

/* A timeout of 0 means wait with no timeout. */
static s32 sem_wait(unsigned int id, u64 timeout_us)
{
    return syscall2_s32(SYS_SEMAPHORE_WAIT, (u64)id, timeout_us);
}

static s32 sem_trywait(unsigned int id)
{
    return syscall1_s32(SYS_SEMAPHORE_TRYWAIT, (u64)id);
}

static s32 sem_post(unsigned int id, int count)
{
    return syscall2_s32(SYS_SEMAPHORE_POST, (u64)id, (u64)(s64)count);
}

static s32 sem_get_value(unsigned int id, volatile int *out)
{
    return syscall2_s32(SYS_SEMAPHORE_GET_VALUE, (u64)id,
                        (u64)(unsigned long)out);
}

static void nap(u64 usec)
{
    (void)syscall1_s32(SYS_TIMER_USLEEP, usec);
}

/* ---- slots ------------------------------------------------------- */

static void rec(unsigned slot, unsigned int value)
{
    result_buf[slot] = value;
}

/* get_value with its output word preset, into a pair of slots. */
static void rec_get_value(unsigned int id, unsigned rc_slot, unsigned val_slot)
{
    s32 rc;

    gv_out = (int)SEMW_PRESET;
    __sync_synchronize();
    rc = sem_get_value(id, &gv_out);
    rec(rc_slot, (unsigned int)rc);
    rec(val_slot, (unsigned int)gv_out);
}

/* ---- bookkeeping of the objects the run holds -------------------- */

static void sem_track(unsigned int id)
{
    if (n_live_sem < SEMW_MAX_SEMS)
        live_sem[n_live_sem++] = id;
}

static void sem_untrack(unsigned int id)
{
    unsigned i;

    for (i = 0; i < n_live_sem; i++) {
        if (live_sem[i] == id) {
            live_sem[i] = live_sem[n_live_sem - 1];
            n_live_sem--;
            return;
        }
    }
}

/* Destroys a semaphore this run holds and records the answer. It stays
 * on the live list if the destroy was refused, so the failure path
 * still tries it. */
static void destroy_tracked(unsigned int id, unsigned slot)
{
    s32 rc = sem_destroy(id);

    rec(slot, (unsigned int)rc);
    if (rc == 0)
        sem_untrack(id);
}

/* ---- the waiters ------------------------------------------------- */

static void waiter_body(unsigned i)
{
    s32 rc = sem_wait((unsigned int)cur_sem, cur_timeout[i]);

    w_rc[i] = (int)rc;
    result_buf[cur_own_rc[i]] = (unsigned int)rc;
    __sync_synchronize();
    result_buf[cur_own_flag[i]] = 1u;
    w_returned[i] = 1u;
    __sync_synchronize();
    syscall1_noreturn(SYS_PPU_THREAD_EXIT, 0);
    for (;;) { }
}

/* One entry per waiter index, so the index never rides on the thread
 * argument. */
static void waiter0(u64 arg) { (void)arg; waiter_body(0); }
static void waiter1(u64 arg) { (void)arg; waiter_body(1); }
static void waiter2(u64 arg) { (void)arg; waiter_body(2); }

static const void *const waiter_fn[SEMW_MAX_WAITERS] = {
    (const void *)&waiter0, (const void *)&waiter1, (const void *)&waiter2
};

/* Creates waiter i joinable, starts it, and sleeps long enough for it
 * to park before the next start. Returns the create's answer. */
static s32 start_waiter(unsigned i, u64 timeout_us,
                        unsigned flag_slot, unsigned rc_slot)
{
    s32 rc;

    w_returned[i] = 0;
    w_rc[i] = 0;
    cur_timeout[i] = timeout_us;
    cur_own_flag[i] = flag_slot;
    cur_own_rc[i] = rc_slot;
    __sync_synchronize();

    rc = cgov_ppu_thread_create(&w_tid[i],
                                (u64)make_thread_param(&w_param[i], waiter_fn[i]),
                                0, 0, SEMW_CHILD_PRIO, SEMW_STACK_SIZE,
                                SEMW_JOINABLE, 0);
    if (rc == 0)
        w_live[i] = 1;
    nap(SEMW_PARK_US);
    return rc;
}

/* The returned flags, as the primordial thread sees them. */
static void snap_flags(unsigned nw, const unsigned *flag_slots)
{
    unsigned i;

    for (i = 0; i < nw; i++)
        rec(flag_slots[i], w_returned[i] ? 1u : 0u);
}

/* The returned flags and, for a waiter that has returned, its wait
 * answer; a waiter still parked records SEMW_PENDING. */
static void snap_waiters(unsigned nw, const unsigned *flag_slots,
                         const unsigned *rc_slots)
{
    unsigned i;

    for (i = 0; i < nw; i++) {
        rec(flag_slots[i], w_returned[i] ? 1u : 0u);
        rec(rc_slots[i], w_returned[i] ? (unsigned int)w_rc[i] : SEMW_PENDING);
    }
}

/* A post of 1 for waiter i if it is still parked, so that it ends. */
static void release_one(unsigned int sem, unsigned i, unsigned post_slot)
{
    if (w_returned[i]) {
        rec(post_slot, SEMW_NOT_CALLED);
        return;
    }
    rec(post_slot, (unsigned int)sem_post(sem, 1));
    nap(SEMW_WAKE_US);
}

/* The same, with the reads class 18 wants after each release post. */
static void release_step(unsigned int sem, unsigned i, unsigned nw,
                         unsigned post_slot, const unsigned *flag_slots,
                         const unsigned *rc_slots,
                         unsigned gv_rc_slot, unsigned gv_val_slot)
{
    unsigned k;

    if (w_returned[i]) {
        rec(post_slot, SEMW_NOT_CALLED);
        for (k = 0; k < nw; k++) {
            rec(flag_slots[k], SEMW_NOT_CALLED);
            rec(rc_slots[k], SEMW_NOT_CALLED);
        }
        rec(gv_rc_slot, SEMW_NOT_CALLED);
        rec(gv_val_slot, SEMW_NOT_CALLED);
        return;
    }
    rec(post_slot, (unsigned int)sem_post(sem, 1));
    nap(SEMW_WAKE_US);
    snap_waiters(nw, flag_slots, rc_slots);
    rec_get_value(sem, gv_rc_slot, gv_val_slot);
}

/* The bound a healthy run never reaches: while a waiter is still
 * parked after its recorded release post, keep posting 1 so that no
 * thread is left in wait and no join hangs. The count of these posts
 * goes into the frame. */
static void drain(unsigned int sem, unsigned nw)
{
    unsigned i, k;

    for (i = 0; i < nw; i++) {
        for (k = 0; k < SEMW_MAX_EXTRA && w_live[i] && !w_returned[i]; k++) {
            (void)sem_post(sem, 1);
            extra_posts++;
            nap(SEMW_WAKE_US);
        }
    }
}

static s32 join_waiter(unsigned i)
{
    s32 rc = syscall2_s32(SYS_PPU_THREAD_JOIN, w_tid[i],
                          (u64)(unsigned long)&join_value);

    if (rc == 0)
        w_live[i] = 0;
    return rc;
}

/* ---- the frame --------------------------------------------------- */

static void finish(unsigned int step, s32 rc)
{
    unsigned i;
    unsigned int missing = 0;

    /* R_EXTRA_POSTS is a data slot, so it is filled before the count of
     * data slots that nobody wrote. */
    rec(R_EXTRA_POSTS, extra_posts);
    for (i = SEMW_FIRST_DATA_SLOT; i < SEMW_RESULT_WORDS; i++) {
        if (result_buf[i] == SEMW_SENTINEL)
            missing++;
    }
    rec(R_FAILED_STEP, step);
    rec(R_FAILED_RC, (unsigned int)rc);
    rec(R_NSLOTS, SEMW_RESULT_WORDS);
    rec(R_SENTINEL_COUNT, missing);

    cgov_write_frame(result_buf, SEMW_RESULT_BYTES);
}

/* The failure path: let every waiter still parked go, join every live
 * waiter, destroy every live semaphore, then write the frame. */
static int fail(unsigned int step, s32 rc)
{
    unsigned i;

    if (cur_sem != 0)
        drain((unsigned int)cur_sem, SEMW_MAX_WAITERS);
    for (i = 0; i < SEMW_MAX_WAITERS; i++) {
        if (w_live[i])
            (void)join_waiter(i);
    }
    while (n_live_sem != 0) {
        unsigned int id = live_sem[n_live_sem - 1];
        n_live_sem--;
        (void)sem_destroy(id);
    }
    finish(step, rc);
    return (int)step;
}

/* ---- classes 1 to 5 ---------------------------------------------- */

struct count_case {
    int initial;
    int maximum;
};

/* 1: initial == a positive maximum, the accepted edge, as a control;
 * 2: initial above the maximum, both positive;
 * 3: a maximum of 0 with initial 0;
 * 4: a negative initial with a positive maximum;
 * 5: a negative maximum with initial 0. */
static const struct count_case count_cases[R_CREATE_CASES] = {
    { 2, 2 }, { 3, 2 }, { 0, 0 }, { -1, 4 }, { 0, -1 }
};

static void probe_create(unsigned k)
{
    s32 rc;
    unsigned int id;

    id_out = SEMW_PRESET;
    __sync_synchronize();
    rc = sem_create(&id_out, count_cases[k].initial, count_cases[k].maximum);
    id = id_out;
    rec(R_CREATE_SLOT(k, R_CREATE_RC), (unsigned int)rc);
    rec(R_CREATE_SLOT(k, R_CREATE_ID_WRITTEN), id != SEMW_PRESET ? 1u : 0u);
    if (rc == 0) {
        sem_track(id);
        destroy_tracked(id, R_CREATE_SLOT(k, R_CREATE_DESTROY_RC));
    } else {
        rec(R_CREATE_SLOT(k, R_CREATE_DESTROY_RC), SEMW_NOT_CALLED);
    }
}

/* ---- classes 6 to 11 --------------------------------------------- */

/* Every semaphore call, in this order, against an id that names no
 * live semaphore. The post of 0 and the post of a negative count carry
 * a bad count as well as a bad id, which shows which check answers
 * first. */
static void probe_dead_id(unsigned int id, unsigned base)
{
    rec(base + R_DEAD_POST1, (unsigned int)sem_post(id, 1));
    rec(base + R_DEAD_POST0, (unsigned int)sem_post(id, 0));
    rec(base + R_DEAD_POSTNEG, (unsigned int)sem_post(id, -1));
    rec(base + R_DEAD_WAIT_T, (unsigned int)sem_wait(id, SEMW_SHORT_US));
    rec(base + R_DEAD_WAIT_U, (unsigned int)sem_wait(id, 0));
    rec_get_value(id, base + R_DEAD_GV_RC, base + R_DEAD_GV_VAL);
    rec(base + R_DEAD_TRYWAIT, (unsigned int)sem_trywait(id));
    rec(base + R_DEAD_DESTROY, (unsigned int)sem_destroy(id));
}

/* ---- slot tables the loops walk ---------------------------------- */

static const unsigned a14_pre[3] = { R_A14_PRE_FLAG(0), R_A14_PRE_FLAG(1), R_A14_PRE_FLAG(2) };
static const unsigned a14_flag[3] = { R_A14_FLAG(0), R_A14_FLAG(1), R_A14_FLAG(2) };
static const unsigned a14_wait[3] = { R_A14_WAIT(0), R_A14_WAIT(1), R_A14_WAIT(2) };
static const unsigned a15_pre[3] = { R_A15_PRE_FLAG(0), R_A15_PRE_FLAG(1), R_A15_PRE_FLAG(2) };
static const unsigned a15_flag[3] = { R_A15_FLAG(0), R_A15_FLAG(1), R_A15_FLAG(2) };
static const unsigned a15_wait[3] = { R_A15_WAIT(0), R_A15_WAIT(1), R_A15_WAIT(2) };

static const unsigned b_pre[1] = { R_B_PRE_FLAG };
static const unsigned b_flag[1] = { R_B_FLAG };
static const unsigned b_wait[1] = { R_B_WAIT };

static const unsigned c_pre[1] = { R_C_PRE_FLAG };
static const unsigned c_flag[1] = { R_C_FLAG };
static const unsigned c_wait[1] = { R_C_WAIT };
static const unsigned c_rel_flag[1] = { R_C_RELEASE_FLAG };
static const unsigned c_rel_wait[1] = { R_C_RELEASE_WAIT };

static const unsigned d_pre[2] = { R_D_PRE_FLAG(0), R_D_PRE_FLAG(1) };
static const unsigned d_flag[2] = { R_D_FLAG(0), R_D_FLAG(1) };
static const unsigned d_wait[2] = { R_D_WAIT(0), R_D_WAIT(1) };
static const unsigned d_ra_flag[2] = { R_D_RA_FLAG(0), R_D_RA_FLAG(1) };
static const unsigned d_ra_wait[2] = { R_D_RA_WAIT(0), R_D_RA_WAIT(1) };
static const unsigned d_rb_flag[2] = { R_D_RB_FLAG(0), R_D_RB_FLAG(1) };
static const unsigned d_rb_wait[2] = { R_D_RB_WAIT(0), R_D_RB_WAIT(1) };

static const unsigned a_join[3] = { R_A_JOIN_RC(0), R_A_JOIN_RC(1), R_A_JOIN_RC(2) };
static const unsigned a_tcreate[3] = { R_A_TCREATE_RC(0), R_A_TCREATE_RC(1), R_A_TCREATE_RC(2) };
static const unsigned a_own_flag[3] = { R_A_OWN_FLAG(0), R_A_OWN_FLAG(1), R_A_OWN_FLAG(2) };
static const unsigned a_own_wait[3] = { R_A_OWN_WAIT(0), R_A_OWN_WAIT(1), R_A_OWN_WAIT(2) };
static const unsigned a_release[3] = { R_A_RELEASE_RC(0), R_A_RELEASE_RC(1), R_A_RELEASE_RC(2) };

/* The three waiters of classes 14 and 15: waiter 0 and waiter 2 with no
 * timeout, waiter 1 with one far longer than the whole run. */
static const u64 a_timeout[3] = { 0, SEMW_LONG_US, 0 };

int main(void)
{
    unsigned i;
    s32 rc;
    unsigned int stale_id, sem;

    for (i = 0; i < SEMW_RESULT_WORDS; i++)
        result_buf[i] = SEMW_SENTINEL;

    n_live_sem = 0;
    extra_posts = 0;
    cur_sem = 0;
    for (i = 0; i < SEMW_MAX_WAITERS; i++) {
        w_live[i] = 0;
        w_returned[i] = 0;
    }

    /* Classes 1 to 5: the count-range refusals of create. Each of these
     * creates is a probe, so a refusal is a recorded answer and never a
     * failed step. */
    for (i = 0; i < R_CREATE_CASES; i++)
        probe_create(i);

    /* The stale id of classes 6 to 11: one semaphore, created and
     * destroyed here, whose id no live semaphore then has. Both calls
     * are setup. */
    id_out = SEMW_PRESET;
    __sync_synchronize();
    rc = sem_create(&id_out, 1, 4);
    rec(R_STALE_CREATE_RC, (unsigned int)rc);
    if (rc != 0)
        return fail(1, rc);
    stale_id = id_out;
    sem_track(stale_id);
    rc = sem_destroy(stale_id);
    rec(R_STALE_DESTROY_RC, (unsigned int)rc);
    if (rc != 0)
        return fail(2, rc);
    sem_untrack(stale_id);
    /* From here on stale_id names no live semaphore. */

    /* Classes 6 to 11, for id 0 and for the stale id. */
    probe_dead_id(0, R_ZERO_BASE);
    probe_dead_id(stale_id, R_STALE_BASE);

    /* Classes 12 and 13: count bookkeeping with nobody parked, on a
     * semaphore whose initial count equals its maximum of 2. */
    id_out = SEMW_PRESET;
    __sync_synchronize();
    rc = sem_create(&id_out, 2, 2);
    rec(R_CNT_CREATE_RC, (unsigned int)rc);
    if (rc != 0)
        return fail(3, rc);
    sem = id_out;
    sem_track(sem);
    rec_get_value(sem, R_CNT_GV0_RC, R_CNT_GV0_VAL);             /* class 12 */
    rec(R_CNT_WAIT_RC, (unsigned int)sem_wait(sem, 0));          /* class 13 */
    rec_get_value(sem, R_CNT_GV1_RC, R_CNT_GV1_VAL);
    rec(R_CNT_TRYWAIT_RC, (unsigned int)sem_trywait(sem));
    rec_get_value(sem, R_CNT_GV2_RC, R_CNT_GV2_VAL);
    destroy_tracked(sem, R_CNT_DESTROY_RC);

    /* Classes 14 and 15: three waiters parked on one semaphore of
     * initial count 0 and maximum 4. */
    id_out = SEMW_PRESET;
    __sync_synchronize();
    rc = sem_create(&id_out, 0, 4);
    rec(R_A_CREATE_RC, (unsigned int)rc);
    if (rc != 0)
        return fail(4, rc);
    sem = id_out;
    sem_track(sem);
    cur_sem = sem;
    for (i = 0; i < 3; i++) {
        rc = start_waiter(i, a_timeout[i], a_own_flag[i], a_own_wait[i]);
        rec(a_tcreate[i], (unsigned int)rc);
        if (rc != 0)
            return fail(5 + i, rc);
    }

    /* Class 14: a post of 1 with three waiters parked. */
    snap_flags(3, a14_pre);
    rec(R_A14_POST_RC, (unsigned int)sem_post(sem, 1));
    nap(SEMW_WAKE_US);
    snap_waiters(3, a14_flag, a14_wait);
    rec_get_value(sem, R_A14_GV_RC, R_A14_GV_VAL);

    /* Class 15: a post of 2 with the remaining waiters parked. */
    snap_flags(3, a15_pre);
    rec(R_A15_POST_RC, (unsigned int)sem_post(sem, 2));
    nap(SEMW_WAKE_US);
    snap_waiters(3, a15_flag, a15_wait);
    rec_get_value(sem, R_A15_GV_RC, R_A15_GV_VAL);

    for (i = 0; i < 3; i++)
        release_one(sem, i, a_release[i]);
    drain(sem, 3);
    for (i = 0; i < 3; i++) {
        rc = join_waiter(i);
        rec(a_join[i], (unsigned int)rc);
        if (rc != 0)
            return fail(8 + i, rc);
    }
    destroy_tracked(sem, R_A_DESTROY_RC);
    cur_sem = 0;

    /* Class 16: one waiter parked on a semaphore of maximum 2, then a
     * post of 2 -- greater than 1 and no greater than the maximum. */
    id_out = SEMW_PRESET;
    __sync_synchronize();
    rc = sem_create(&id_out, 0, 2);
    rec(R_B_CREATE_RC, (unsigned int)rc);
    if (rc != 0)
        return fail(11, rc);
    sem = id_out;
    sem_track(sem);
    cur_sem = sem;
    rc = start_waiter(0, 0, R_B_OWN_FLAG, R_B_OWN_WAIT);
    rec(R_B_TCREATE_RC, (unsigned int)rc);
    if (rc != 0)
        return fail(12, rc);
    snap_flags(1, b_pre);
    rec(R_B_POST_RC, (unsigned int)sem_post(sem, 2));
    nap(SEMW_WAKE_US);
    snap_waiters(1, b_flag, b_wait);
    rec_get_value(sem, R_B_GV_RC, R_B_GV_VAL);
    release_one(sem, 0, R_B_RELEASE_RC);
    drain(sem, 1);
    rc = join_waiter(0);
    rec(R_B_JOIN_RC, (unsigned int)rc);
    if (rc != 0)
        return fail(13, rc);
    destroy_tracked(sem, R_B_DESTROY_RC);
    cur_sem = 0;

    /* Class 17: one waiter parked on a semaphore of maximum 2, then a
     * post of 4 -- past the maximum and past the one parked waiter
     * plus the 2 of room below the maximum. */
    id_out = SEMW_PRESET;
    __sync_synchronize();
    rc = sem_create(&id_out, 0, 2);
    rec(R_C_CREATE_RC, (unsigned int)rc);
    if (rc != 0)
        return fail(14, rc);
    sem = id_out;
    sem_track(sem);
    cur_sem = sem;
    rc = start_waiter(0, 0, R_C_OWN_FLAG, R_C_OWN_WAIT);
    rec(R_C_TCREATE_RC, (unsigned int)rc);
    if (rc != 0)
        return fail(15, rc);
    snap_flags(1, c_pre);
    rec(R_C_POST_RC, (unsigned int)sem_post(sem, 4));
    nap(SEMW_WAKE_US);
    snap_waiters(1, c_flag, c_wait);
    rec_get_value(sem, R_C_GV_RC, R_C_GV_VAL);
    release_step(sem, 0, 1, R_C_RELEASE_RC, c_rel_flag, c_rel_wait,
                 R_C_RELEASE_GV_RC, R_C_RELEASE_GV_VAL);
    drain(sem, 1);
    rc = join_waiter(0);
    rec(R_C_JOIN_RC, (unsigned int)rc);
    if (rc != 0)
        return fail(16, rc);
    destroy_tracked(sem, R_C_DESTROY_RC);
    cur_sem = 0;

    /* Class 18: two waiters parked on a semaphore of maximum 1, then a
     * post of 2 -- past the maximum, but no more than the two parked
     * waiters could take. */
    id_out = SEMW_PRESET;
    __sync_synchronize();
    rc = sem_create(&id_out, 0, 1);
    rec(R_D_CREATE_RC, (unsigned int)rc);
    if (rc != 0)
        return fail(17, rc);
    sem = id_out;
    sem_track(sem);
    cur_sem = sem;
    for (i = 0; i < 2; i++) {
        rc = start_waiter(i, 0, R_D_OWN_FLAG(i), R_D_OWN_WAIT(i));
        rec(R_D_TCREATE_RC(i), (unsigned int)rc);
        if (rc != 0)
            return fail(18 + i, rc);
    }
    snap_flags(2, d_pre);
    rec(R_D_POST_RC, (unsigned int)sem_post(sem, 2));
    nap(SEMW_WAKE_US);
    snap_waiters(2, d_flag, d_wait);
    rec_get_value(sem, R_D_GV_RC, R_D_GV_VAL);
    release_step(sem, 0, 2, R_D_RA_POST_RC, d_ra_flag, d_ra_wait,
                 R_D_RA_GV_RC, R_D_RA_GV_VAL);
    release_step(sem, 1, 2, R_D_RB_POST_RC, d_rb_flag, d_rb_wait,
                 R_D_RB_GV_RC, R_D_RB_GV_VAL);
    drain(sem, 2);
    for (i = 0; i < 2; i++) {
        rc = join_waiter(i);
        rec(R_D_JOIN_RC(i), (unsigned int)rc);
        if (rc != 0)
            return fail(20 + i, rc);
    }
    destroy_tracked(sem, R_D_DESTROY_RC);
    cur_sem = 0;

    finish(0, 0);
    return 0;
}
