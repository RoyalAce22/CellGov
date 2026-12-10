/* PPU program: how an LV2 event flag satisfies its waiters. The
 * primordial thread and the PPU threads it creates exercise an AND wait
 * filled one bit at a time, a chain of waits that forces four workers
 * of unlike priorities to finish one after another, a repeated OR wait
 * with the clear-requested-bits rule, which parked waiter a set hands
 * its bit to under each wake protocol, what a cancel does to parked
 * waiters, and two threads racing one trywait for one bit.
 *
 * The calls, by raw LV2 system call number out of cgov_lv2_syscalls.h:
 * sys_event_flag_create (82), destroy (83), wait (85), trywait (86),
 * set (87), clear (118, unused here), cancel (132) and get (139), plus
 * sys_timer_usleep (141) for the pauses and _sys_ppu_thread_create (52),
 * sys_ppu_thread_start (53), sys_ppu_thread_exit (41) and
 * sys_ppu_thread_join (44) for the threads. Argument order, one 64-bit
 * register each:
 *   create  (u32 *id, const attr *, u64 init)
 *   destroy (u32 id)
 *   wait    (u32 id, u64 bitptn, u64 mode, u64 *result, u64 timeout_us)
 *   trywait (u32 id, u64 bitptn, u64 mode, u64 *result)
 *   set     (u32 id, u64 bitptn)
 *   cancel  (u32 id, u32 *count)
 *   get     (u32 id, u64 *value)
 *
 * A thread knows another has parked only by a deliberate pause of
 * PAUSE_US after the other is created, never by spinning. Every wait
 * that could fail to return carries a TMO_US timeout, far above those
 * pauses, so a broken wake ends as a recorded timeout instead of a
 * hang. The one exception is class 34, whose two waiters park with no
 * timeout because the cancel is what must wake them; should the cancel
 * leave them parked, the main thread's bounded wait falls through and
 * it sets their bit to release them, and records that it had to.
 *
 * A lower PPU thread priority number is a higher priority. The main
 * thread runs at 1001; the workers sit at 998, 1000, 1002 and 1004, so
 * some are higher and some lower than it.
 *
 * ppu/slots.h names every slot of the frame; the manifest's layout
 * comment repeats the list with its meanings. Each thread writes only
 * its own slots.
 */

#include <sys/process.h>
#include <lv2/thread.h>
#include <sys/tty.h>

#include "cgov_out.h"
#include "cgov_lv2.h"
#include "cgov_ppu.h"

#include "slots.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define THREAD_JOINABLE 1
#define STACK_SIZE      0x4000

#define PRIO_HI    998ULL   /* higher priority than the main thread */
#define PRIO_MID  1000ULL   /* higher priority than the main thread */
#define PRIO_LO   1002ULL   /* lower priority than the main thread */
#define PRIO_LO2  1004ULL   /* lower priority still */

/* A few milliseconds: long enough for a thread just created to reach
 * its wait and park. */
#define PAUSE_US  8000ULL
/* The pause of the two trywaiting threads of class 36: they are both
 * released well after the main thread has set the single bit. */
#define GATE_US   64000ULL
/* Every wait's timeout: far above the pauses, so it never elapses on a
 * healthy run. */
#define TMO_US    1000000ULL
/* The bounded wait for a non-joinable thread's report word: up to
 * REPORT_TRIES pauses, 320 ms in all. */
#define REPORT_TRIES 40

/* The wait mode word: low nibble 1 (AND) or 2 (OR); high nibble empty
 * or 0x10, clear the bits the caller asked for on a match. */
#define MODE_AND        0x01ULL
#define MODE_OR         0x02ULL
#define MODE_CLEAR_REQ  0x10ULL

/* Class 29: three bits of one pattern, in both 32-bit halves. */
#define B29_BIT1 0x0000000000000004ULL
#define B29_BIT2 0x0000000100000000ULL
#define B29_BIT3 0x8000000000000000ULL
#define B29_PTN  (B29_BIT1 | B29_BIT2 | B29_BIT3)

/* Class 30: the go bit the main thread sets, and one bit per worker.
 * Worker k waits for the go bit and the bits of workers 0..k-1, so the
 * mask of worker k is (1 << (k + 1)) - 1. */
#define B30_GO        0x1ULL
#define B30_BIT(k)    (1ULL << ((k) + 1))
#define B30_MASK(k)   ((1ULL << ((k) + 1)) - 1ULL)
#define B30_WORKERS   4

/* Class 31: one bit per worker, and a bit the flag starts with that
 * lies outside the collector's pattern, so that a clearing wake shows
 * whether it keeps the bits it was not asked about. */
#define B31_BIT0   0x0000000000000002ULL
#define B31_BIT1   0x0000000000000004ULL
#define B31_BIT2   0x0000000100000000ULL
#define B31_PTN    (B31_BIT0 | B31_BIT1 | B31_BIT2)
#define B31_EXTRA  0x4000000000000000ULL
#define B31_WORKERS 3

/* Classes 32 and 33: the one bit every waiter waits for, with the
 * clear-requested-bits rule, so each set satisfies exactly one. */
#define B32_BIT   0x0000000000000008ULL
#define B32_WAITERS 3

/* Class 34: a value the cancel must leave alone, and a bit the probe
 * never sets on a healthy run. */
#define B34_VALUE 0x0000000000000020ULL
#define B34_BIT   0x0000000200000000ULL

/* Class 36: the single bit the main thread sets once. */
#define B36_BIT   0x0000000000000040ULL

/* The step numbers of the calls the probe depends on. */
#define STEP_USLEEP 90

static volatile unsigned char result_buf[CGEF_RESULT_BYTES] __attribute__((aligned(128)));

CGOV_DEFINE_PUT(result_buf)

static u64 slot_get(unsigned slot)
{
    u64 v = 0;
    unsigned i;
    for (i = 0; i < 8; i++)
        v = (v << 8) | result_buf[slot * 8 + i];
    return v;
}

/* Each _0.._n run of slots is contiguous: a thread indexes its run by
 * its own number. */
#define RUN2(b) ((b##_1) == (b##_0) + 1)
#define RUN3(b) (RUN2(b) && (b##_2) == (b##_0) + 2)
#define RUN4(b) (RUN3(b) && (b##_3) == (b##_0) + 3)

typedef char slot_runs_are_contiguous[(
    RUN4(B30_CREATE_THREAD_RC) && RUN4(B30_WAIT_RC) && RUN4(B30_WAIT_RES) &&
    RUN4(B30_SEQ) && RUN4(B30_SET_RC) && RUN4(B30_JOIN_RC) &&
    RUN4(B30_JOIN_VALUE) &&
    RUN3(B31_CREATE_WORKER_RC) && RUN3(B31_WORKER_SET_RC) &&
    RUN3(B31_WAIT_RC) && RUN3(B31_WAIT_RES) && RUN3(B31_VALUE_AFTER) &&
    RUN3(B31_GET_RC) && RUN3(B31_JOIN_WORKER_RC) &&
    RUN3(B31_JOIN_WORKER_VALUE) &&
    RUN3(B32_CREATE_WAITER_RC) && RUN3(B32_SET_RC) && RUN3(B32_RECV) &&
    RUN3(B32_WAIT_RC) && RUN3(B32_WAIT_RES) && RUN3(B32_VALUE_AFTER) &&
    RUN3(B32_GET_RC) && RUN3(B32_JOIN_RC) && RUN3(B32_JOIN_VALUE) &&
    RUN3(B33_CREATE_WAITER_RC) && RUN3(B33_SET_RC) && RUN3(B33_RECV) &&
    RUN3(B33_WAIT_RC) && RUN3(B33_WAIT_RES) && RUN3(B33_VALUE_AFTER) &&
    RUN3(B33_GET_RC) && RUN3(B33_JOIN_RC) && RUN3(B33_JOIN_VALUE) &&
    RUN2(B34_CREATE_WAITER_RC) && RUN2(B34_WAIT_RC) &&
    RUN2(B34_RES_WORD) && RUN2(B34_REPORTED) &&
    RUN2(B36_CREATE_THREAD_RC) && RUN2(B36_TRYWAIT_RC) &&
    RUN2(B36_RES_WORD) && RUN2(B36_REPORTED)) ? 1 : -1];

/* The 32-byte event flag attribute block, big-endian: protocol at 0,
 * pshared at 4, ipc_key at 8, flags at 16, type at 20 and an 8-byte
 * name at 24. Protocol 1 wakes in park order and 2 by thread priority;
 * pshared 0x200 is not process shared; type 0x20000 admits several
 * waiters. */
struct ef_attr {
    unsigned int protocol;
    unsigned int pshared;
    unsigned long long ipc_key;
    unsigned int flags;
    unsigned int type;
    char name[8];
};

typedef char ef_attr_is_32_bytes[sizeof(struct ef_attr) == 32 ? 1 : -1];

#define EF_PROTOCOL_FIFO 1u
#define EF_PROTOCOL_PRIO 2u
#define EF_NOT_PSHARED   0x200u
#define EF_TYPE_MANY     0x20000u

static struct ef_attr attr_prio = {
    EF_PROTOCOL_PRIO, EF_NOT_PSHARED, 0, 0, EF_TYPE_MANY,
    { 'c', 'g', 'e', 'f', 'p', 'r', 'i', 0 }
};
static struct ef_attr attr_fifo = {
    EF_PROTOCOL_FIFO, EF_NOT_PSHARED, 0, 0, EF_TYPE_MANY,
    { 'c', 'g', 'e', 'f', 'f', 'i', 'f', 0 }
};

#define EA(p) ((u64)(unsigned long)(p))

static s32 ef_create(unsigned int *id, const struct ef_attr *attr, u64 init)
{
    return syscall3_s32(SYS_EVENT_FLAG_CREATE, EA(id), EA(attr), init);
}

static s32 ef_destroy(u64 id)
{
    return syscall1_s32(SYS_EVENT_FLAG_DESTROY, id);
}

static s32 ef_wait(u64 id, u64 ptn, u64 mode, volatile unsigned long long *res, u64 tmo)
{
    return syscall5_s32(SYS_EVENT_FLAG_WAIT, id, ptn, mode, EA(res), tmo);
}

static s32 ef_trywait(u64 id, u64 ptn, u64 mode, volatile unsigned long long *res)
{
    return syscall4_s32(SYS_EVENT_FLAG_TRYWAIT, id, ptn, mode, EA(res));
}

static s32 ef_set(u64 id, u64 ptn)
{
    return syscall2_s32(SYS_EVENT_FLAG_SET, id, ptn);
}

static s32 ef_cancel(u64 id, volatile unsigned int *count)
{
    return syscall2_s32(SYS_EVENT_FLAG_CANCEL, id, EA(count));
}

static s32 ef_get(u64 id, volatile unsigned long long *value)
{
    return syscall2_s32(SYS_EVENT_FLAG_GET, id, EA(value));
}

/* The first step that failed, and its return code. Only the main thread
 * writes here, so the record needs no lock; a worker's answers go to
 * the worker's own slots, and the main thread looks at them once the
 * worker has finished. */
static unsigned int failed_step;

static void need(unsigned int step, s32 rc)
{
    if (rc != 0 && failed_step == 0) {
        failed_step = step;
        put(B_FAIL_STEP, step);
        put(B_FAIL_RC, (u64)(long long)rc);
    }
}

static void pause_us(u64 us)
{
    need(STEP_USLEEP, syscall1_s32(SYS_TIMER_USLEEP, us));
}

/* The flags, one per class group. */
static unsigned int id_w1, id_w2, id_w3, id_w4, id_w5, id_w6, id_w7;

/* The kernel's output words, one per thread and per call site. */
static volatile unsigned long long res29;
static volatile unsigned long long res30[B30_WORKERS];
static volatile unsigned long long res31[B31_WORKERS];
static volatile unsigned long long val31[B31_WORKERS];
static volatile unsigned long long res32[B32_WAITERS];
static volatile unsigned long long res33[B32_WAITERS];
static volatile unsigned long long res34[2];
static volatile unsigned long long res36[2];
static volatile unsigned long long out_value;
static volatile unsigned int out_count;
static volatile unsigned long long join_value;

/* The shared order records and the report words of the non-joinable
 * threads. */
static volatile unsigned int done29;
static volatile unsigned int seq30;
static volatile unsigned int recv32;
static volatile unsigned int recv33;
static volatile unsigned int reported34[2];
static volatile unsigned int reported36[2];

/* Class 29: one AND waiter for a pattern of three bits, no clear. */
static void t29(u64 arg)
{
    s32 rc;

    (void)arg;
    rc = ef_wait(id_w1, B29_PTN, MODE_AND, &res29, TMO_US);
    put(B29_WAIT_RC, (u64)(long long)rc);
    put(B29_WAIT_RES, res29);
    __sync_synchronize();
    done29 = 1;
    __sync_synchronize();
    syscall1_noreturn(SYS_PPU_THREAD_EXIT, 0x29);
    for (;;) { }
}

/* Class 30: worker k waits for the go bit and every earlier worker's
 * bit, takes the next sequence number, then sets its own bit. */
static void t30(u64 arg)
{
    unsigned k = (unsigned)arg;
    s32 rc;

    rc = ef_wait(id_w2, B30_MASK(k), MODE_AND, &res30[k], TMO_US);
    put(B30_WAIT_RC_0 + k, (u64)(long long)rc);
    put(B30_WAIT_RES_0 + k, res30[k]);
    put(B30_SEQ_0 + k, (u64)(__sync_fetch_and_add(&seq30, 1u) + 1u));
    put(B30_SET_RC_0 + k, (u64)(long long)ef_set(id_w2, B30_BIT(k)));
    syscall1_noreturn(SYS_PPU_THREAD_EXIT, 0x300 + k);
    for (;;) { }
}

/* Class 31: the collector takes three OR wakes in a row, each clearing
 * the bits it asked for, and reads the value after each. */
static void t31_collector(u64 arg)
{
    unsigned i;

    (void)arg;
    for (i = 0; i < B31_WORKERS; i++) {
        s32 rc = ef_wait(id_w3, B31_PTN, MODE_CLEAR_REQ | MODE_OR,
                         &res31[i], TMO_US);
        put(B31_WAIT_RC_0 + i, (u64)(long long)rc);
        put(B31_WAIT_RES_0 + i, res31[i]);
        put(B31_GET_RC_0 + i, (u64)(long long)ef_get(id_w3, &val31[i]));
        put(B31_VALUE_AFTER_0 + i, val31[i]);
    }
    syscall1_noreturn(SYS_PPU_THREAD_EXIT, 0x310);
    for (;;) { }
}

static const u64 b31_bits[B31_WORKERS] = { B31_BIT0, B31_BIT1, B31_BIT2 };

/* Class 31: worker k sets its own bit and leaves. */
static void t31_worker(u64 arg)
{
    unsigned k = (unsigned)arg;

    put(B31_WORKER_SET_RC_0 + k, (u64)(long long)ef_set(id_w3, b31_bits[k]));
    syscall1_noreturn(SYS_PPU_THREAD_EXIT, 0x320 + k);
    for (;;) { }
}

/* Classes 32 and 33: a waiter for the single bit, with the
 * clear-requested-bits rule, so each set satisfies exactly one of
 * them. On waking it claims the next receipt slot, which records which
 * waiter the set reached. */
static void t32(u64 arg)
{
    unsigned k = (unsigned)arg;
    unsigned idx;
    s32 rc;

    rc = ef_wait(id_w4, B32_BIT, MODE_CLEAR_REQ | MODE_OR, &res32[k], TMO_US);
    put(B32_WAIT_RC_0 + k, (u64)(long long)rc);
    put(B32_WAIT_RES_0 + k, res32[k]);
    idx = __sync_fetch_and_add(&recv32, 1u);
    if (idx < B32_WAITERS)
        put(B32_RECV_0 + idx, (u64)(k + 1));
    syscall1_noreturn(SYS_PPU_THREAD_EXIT, 0x330 + k);
    for (;;) { }
}

static void t33(u64 arg)
{
    unsigned k = (unsigned)arg;
    unsigned idx;
    s32 rc;

    rc = ef_wait(id_w5, B32_BIT, MODE_CLEAR_REQ | MODE_OR, &res33[k], TMO_US);
    put(B33_WAIT_RC_0 + k, (u64)(long long)rc);
    put(B33_WAIT_RES_0 + k, res33[k]);
    idx = __sync_fetch_and_add(&recv33, 1u);
    if (idx < B32_WAITERS)
        put(B33_RECV_0 + idx, (u64)(k + 1));
    syscall1_noreturn(SYS_PPU_THREAD_EXIT, 0x340 + k);
    for (;;) { }
}

/* Class 34: a waiter with no timeout, which only the cancel can wake.
 * It is created without the joinable flag, so it reports its answer and
 * its result word through memory before it exits (class 37). */
static void t34(u64 arg)
{
    unsigned k = (unsigned)arg;
    s32 rc;

    rc = ef_wait(id_w6, B34_BIT, MODE_AND, &res34[k], 0);
    put(B34_WAIT_RC_0 + k, (u64)(long long)rc);
    put(B34_RES_WORD_0 + k, res34[k]);
    __sync_synchronize();
    reported34[k] = 1;
    __sync_synchronize();
    syscall1_noreturn(SYS_PPU_THREAD_EXIT, 0);
    for (;;) { }
}

/* Class 36: both threads pause first, so that the single bit is already
 * set when they are released together; each then trywaits for it once,
 * with the clear-requested-bits rule. Not joinable either (class 37). */
static void t36(u64 arg)
{
    unsigned k = (unsigned)arg;
    s32 rc;

    (void)syscall1_s32(SYS_TIMER_USLEEP, GATE_US);
    rc = ef_trywait(id_w7, B36_BIT, MODE_CLEAR_REQ | MODE_OR, &res36[k]);
    put(B36_TRYWAIT_RC_0 + k, (u64)(long long)rc);
    put(B36_RES_WORD_0 + k, res36[k]);
    __sync_synchronize();
    reported36[k] = 1;
    __sync_synchronize();
    syscall1_noreturn(SYS_PPU_THREAD_EXIT, 0);
    for (;;) { }
}

#define NTHREADS 19

static unsigned long long tids[NTHREADS];
static struct cg_thread_param params[NTHREADS];

static s32 spawn(unsigned n, const void *fn, u64 arg, u64 prio, u64 flags)
{
    return cgov_ppu_thread_create(&tids[n], make_thread_param(&params[n], fn),
                                  arg, 0, prio, STACK_SIZE, flags, 0);
}

/* join(n) into rc_slot and value_slot, with the exit-value word preset
 * to its sentinel. */
static void record_join(unsigned n, unsigned rc_slot, unsigned value_slot,
                        unsigned int step)
{
    s32 rc;

    join_value = CGEF_OUT_SENTINEL64;
    rc = syscall2_s32(SYS_PPU_THREAD_JOIN, tids[n], EA(&join_value));
    put(rc_slot, (u64)(long long)rc);
    put(value_slot, join_value);
    need(step, rc);
}

/* get(id) into value_slot and rc_slot, with the value word preset. */
static void record_get(u64 id, unsigned value_slot, unsigned rc_slot,
                       unsigned int step)
{
    s32 rc;

    out_value = CGEF_OUT_SENTINEL64;
    rc = ef_get(id, &out_value);
    put(value_slot, out_value);
    put(rc_slot, (u64)(long long)rc);
    need(step, rc);
}

/* The bounded wait of class 37: up to REPORT_TRIES pauses for a
 * non-joinable thread's report word. It pauses, it never spins. */
static unsigned int wait_report(volatile unsigned int *word)
{
    unsigned i;

    for (i = 0; i < REPORT_TRIES; i++) {
        __sync_synchronize();
        if (*word)
            return 1;
        pause_us(PAUSE_US);
    }
    __sync_synchronize();
    return *word ? 1u : 0u;
}

/* The on-console half of the frame-slot self-check: count the slots
 * that still hold the slot sentinel, where a value was expected, record
 * that count and write the frame. */
static void write_result_frame(void)
{
    unsigned int slot, unwritten = 0;

    for (slot = B_SENTINEL_COUNT + 1; slot < CGEF_SLOT_COUNT; slot++) {
        if (slot_get(slot) == CGEF_SLOT_SENTINEL)
            unwritten++;
    }
    put(B_SENTINEL_COUNT, unwritten);
    cgov_write_frame(result_buf, CGEF_RESULT_BYTES);
}

static int __attribute__((noinline)) abort_frame(unsigned int step, s32 rc)
{
    put(B_FAIL_STEP, step);
    put(B_FAIL_RC, (u64)(long long)rc);
    write_result_frame();
    return (int)step;
}

int main(void)
{
    unsigned int slot, k, i;
    s32 rc;

    for (slot = 0; slot < CGEF_SLOT_COUNT; slot++)
        put(slot, CGEF_SLOT_SENTINEL);
    put(B_FAIL_STEP, 0);
    put(B_FAIL_RC, 0);

    res29 = CGEF_OUT_SENTINEL64;
    for (i = 0; i < B30_WORKERS; i++)
        res30[i] = CGEF_OUT_SENTINEL64;
    for (i = 0; i < B31_WORKERS; i++) {
        res31[i] = CGEF_OUT_SENTINEL64;
        val31[i] = CGEF_OUT_SENTINEL64;
    }
    for (i = 0; i < B32_WAITERS; i++) {
        res32[i] = CGEF_OUT_SENTINEL64;
        res33[i] = CGEF_OUT_SENTINEL64;
    }
    for (i = 0; i < 2; i++) {
        res34[i] = CGEF_OUT_SENTINEL64;
        res36[i] = CGEF_OUT_SENTINEL64;
    }

    /* ---- Class 29: one AND waiter, one bit per set ---------------- */
    rc = ef_create(&id_w1, &attr_prio, 0);
    put(B29_CREATE_FLAG_RC, (u64)(long long)rc);
    if (rc != 0)
        return abort_frame(1, rc);
    rc = spawn(0, (const void *)&t29, 0, PRIO_HI, THREAD_JOINABLE);
    put(B29_CREATE_THREAD_RC, (u64)(long long)rc);
    if (rc != 0)
        return abort_frame(2, rc);
    pause_us(PAUSE_US);                  /* the waiter parks */
    rc = ef_set(id_w1, B29_BIT1);
    put(B29_SET1_RC, (u64)(long long)rc);
    need(3, rc);
    pause_us(PAUSE_US);
    put(B29_DONE_AFTER_SET1, done29);
    rc = ef_set(id_w1, B29_BIT2);
    put(B29_SET2_RC, (u64)(long long)rc);
    need(4, rc);
    pause_us(PAUSE_US);
    put(B29_DONE_AFTER_SET2, done29);
    rc = ef_set(id_w1, B29_BIT3);        /* the last bit, and the wake */
    put(B29_SET3_RC, (u64)(long long)rc);
    need(5, rc);
    pause_us(PAUSE_US);
    put(B29_DONE_AFTER_SET3, done29);
    record_get(id_w1, B29_VALUE_AFTER_WAKE, B29_GET_RC, 6);
    record_join(0, B29_JOIN_RC, B29_JOIN_VALUE, 7);
    need(8, (s32)slot_get(B29_WAIT_RC));
    rc = ef_destroy(id_w1);
    put(B29_DESTROY_RC, (u64)(long long)rc);
    need(9, rc);

    /* ---- Class 30: a chain of four workers ------------------------ */
    rc = ef_create(&id_w2, &attr_prio, 0);
    put(B30_CREATE_FLAG_RC, (u64)(long long)rc);
    if (rc != 0)
        return abort_frame(10, rc);
    /* Every worker is created, and parks, before the first can finish.
     * The priorities run 1004, 998, 1002, 1000 down the chain, so the
     * finishing order the chain forces is not the priority order. */
    {
        static const u64 b30_prio[B30_WORKERS] = {
            PRIO_LO2, PRIO_HI, PRIO_LO, PRIO_MID
        };
        for (k = 0; k < B30_WORKERS; k++) {
            rc = spawn(1 + k, (const void *)&t30, k, b30_prio[k],
                       THREAD_JOINABLE);
            put(B30_CREATE_THREAD_RC_0 + k, (u64)(long long)rc);
            if (rc != 0)
                return abort_frame(11, rc);
            pause_us(PAUSE_US);          /* the worker parks */
        }
    }
    rc = ef_set(id_w2, B30_GO);
    put(B30_SET_GO_RC, (u64)(long long)rc);
    need(12, rc);
    pause_us(PAUSE_US * 4);
    for (k = 0; k < B30_WORKERS; k++)
        record_join(1 + k, B30_JOIN_RC_0 + k, B30_JOIN_VALUE_0 + k, 13);
    for (k = 0; k < B30_WORKERS; k++)
        need(14, (s32)slot_get(B30_WAIT_RC_0 + k));
    record_get(id_w2, B30_VALUE_AFTER, B30_GET_RC, 15);
    rc = ef_destroy(id_w2);
    put(B30_DESTROY_RC, (u64)(long long)rc);
    need(16, rc);

    /* ---- Class 31: a repeated OR collector ------------------------ */
    rc = ef_create(&id_w3, &attr_prio, B31_EXTRA);
    put(B31_CREATE_FLAG_RC, (u64)(long long)rc);
    if (rc != 0)
        return abort_frame(17, rc);
    rc = spawn(5, (const void *)&t31_collector, 0, PRIO_HI, THREAD_JOINABLE);
    put(B31_CREATE_COLLECTOR_RC, (u64)(long long)rc);
    if (rc != 0)
        return abort_frame(18, rc);
    pause_us(PAUSE_US);                  /* the collector parks */
    {
        static const u64 b31_prio[B31_WORKERS] = {
            PRIO_LO, PRIO_MID, PRIO_LO2
        };
        for (k = 0; k < B31_WORKERS; k++) {
            rc = spawn(6 + k, (const void *)&t31_worker, k, b31_prio[k],
                       THREAD_JOINABLE);
            put(B31_CREATE_WORKER_RC_0 + k, (u64)(long long)rc);
            if (rc != 0)
                return abort_frame(19, rc);
            /* One worker signals per pause, so the collector takes one
             * wake at a time and its value read sits between them. */
            pause_us(PAUSE_US * 2);
        }
    }
    record_join(5, B31_JOIN_COLLECTOR_RC, B31_JOIN_COLLECTOR_VALUE, 20);
    for (k = 0; k < B31_WORKERS; k++)
        record_join(6 + k, B31_JOIN_WORKER_RC_0 + k,
                    B31_JOIN_WORKER_VALUE_0 + k, 21);
    for (k = 0; k < B31_WORKERS; k++)
        need(22, (s32)slot_get(B31_WAIT_RC_0 + k));
    rc = ef_destroy(id_w3);
    put(B31_DESTROY_RC, (u64)(long long)rc);
    need(23, rc);

    /* ---- Class 32: wake order under the priority protocol --------- */
    rc = ef_create(&id_w4, &attr_prio, 0);
    put(B32_CREATE_FLAG_RC, (u64)(long long)rc);
    if (rc != 0)
        return abort_frame(24, rc);
    /* Park order 0, 1, 2; priorities 1002, 998, 1000, so the park order
     * is neither ascending nor descending in priority. */
    {
        static const u64 b32_prio[B32_WAITERS] = {
            PRIO_LO, PRIO_HI, PRIO_MID
        };
        for (k = 0; k < B32_WAITERS; k++) {
            rc = spawn(9 + k, (const void *)&t32, k, b32_prio[k],
                       THREAD_JOINABLE);
            put(B32_CREATE_WAITER_RC_0 + k, (u64)(long long)rc);
            if (rc != 0)
                return abort_frame(25, rc);
            pause_us(PAUSE_US);          /* this waiter parks */
        }
    }
    /* All three are parked. Each set satisfies exactly one of them. */
    for (k = 0; k < B32_WAITERS; k++) {
        rc = ef_set(id_w4, B32_BIT);
        put(B32_SET_RC_0 + k, (u64)(long long)rc);
        need(26, rc);
        pause_us(PAUSE_US);
        record_get(id_w4, B32_VALUE_AFTER_0 + k, B32_GET_RC_0 + k, 27);
    }
    for (k = 0; k < B32_WAITERS; k++)
        record_join(9 + k, B32_JOIN_RC_0 + k, B32_JOIN_VALUE_0 + k, 28);
    for (k = 0; k < B32_WAITERS; k++)
        need(29, (s32)slot_get(B32_WAIT_RC_0 + k));
    rc = ef_destroy(id_w4);
    put(B32_DESTROY_RC, (u64)(long long)rc);
    need(30, rc);

    /* ---- Class 33: the same arrangement, FIFO protocol ------------ */
    rc = ef_create(&id_w5, &attr_fifo, 0);
    put(B33_CREATE_FLAG_RC, (u64)(long long)rc);
    if (rc != 0)
        return abort_frame(31, rc);
    {
        static const u64 b33_prio[B32_WAITERS] = {
            PRIO_LO, PRIO_HI, PRIO_MID
        };
        for (k = 0; k < B32_WAITERS; k++) {
            rc = spawn(12 + k, (const void *)&t33, k, b33_prio[k],
                       THREAD_JOINABLE);
            put(B33_CREATE_WAITER_RC_0 + k, (u64)(long long)rc);
            if (rc != 0)
                return abort_frame(32, rc);
            pause_us(PAUSE_US);
        }
    }
    for (k = 0; k < B32_WAITERS; k++) {
        rc = ef_set(id_w5, B32_BIT);
        put(B33_SET_RC_0 + k, (u64)(long long)rc);
        need(33, rc);
        pause_us(PAUSE_US);
        record_get(id_w5, B33_VALUE_AFTER_0 + k, B33_GET_RC_0 + k, 34);
    }
    for (k = 0; k < B32_WAITERS; k++)
        record_join(12 + k, B33_JOIN_RC_0 + k, B33_JOIN_VALUE_0 + k, 35);
    for (k = 0; k < B32_WAITERS; k++)
        need(36, (s32)slot_get(B33_WAIT_RC_0 + k));
    rc = ef_destroy(id_w5);
    put(B33_DESTROY_RC, (u64)(long long)rc);
    need(37, rc);

    /* ---- Classes 34, 35 and 37: a cancel with two parked waiters -- */
    rc = ef_create(&id_w6, &attr_prio, B34_VALUE);
    put(B34_CREATE_FLAG_RC, (u64)(long long)rc);
    if (rc != 0)
        return abort_frame(38, rc);
    {
        static const u64 b34_prio[2] = { PRIO_MID, PRIO_LO };
        for (k = 0; k < 2; k++) {
            /* No joinable flag: class 37. */
            rc = spawn(15 + k, (const void *)&t34, k, b34_prio[k], 0);
            put(B34_CREATE_WAITER_RC_0 + k, (u64)(long long)rc);
            if (rc != 0) {
                /* A waiter already parked here has no timeout, so
                 * release it before giving up on the class. */
                (void)ef_set(id_w6, B34_BIT);
                return abort_frame(39, rc);
            }
            pause_us(PAUSE_US);          /* this waiter parks */
        }
    }
    out_count = CGEF_OUT_SENTINEL32;
    rc = ef_cancel(id_w6, &out_count);
    put(B34_CANCEL_RC, (u64)(long long)rc);
    put(B34_CANCEL_COUNT, out_count);
    need(40, rc);
    /* Class 35: a cancel does not change the value. */
    record_get(id_w6, B35_VALUE_AFTER_CANCEL, B35_GET_RC, 41);
    put(B34_REPORTED_0, wait_report(&reported34[0]));
    put(B34_REPORTED_1, wait_report(&reported34[1]));
    if (reported34[0] && reported34[1]) {
        put(B34_RESCUE_USED, 0);
        put(B34_RESCUE_SET_RC, CGEF_SLOT_NOT_NEEDED);
    } else {
        /* The cancel left a waiter parked. Set its bit so that the
         * process can still finish, and record that it was needed. */
        put(B34_RESCUE_USED, 1);
        put(B34_RESCUE_SET_RC, (u64)(long long)ef_set(id_w6, B34_BIT));
        need(42, -1);
        put(B34_REPORTED_0, wait_report(&reported34[0]));
        put(B34_REPORTED_1, wait_report(&reported34[1]));
    }
    pause_us(PAUSE_US * 4);              /* both waiters leave the kernel */
    rc = ef_destroy(id_w6);
    put(B34_DESTROY_RC, (u64)(long long)rc);
    need(43, rc);

    /* ---- Classes 36 and 37: two trywaits for one bit -------------- */
    rc = ef_create(&id_w7, &attr_prio, 0);
    put(B36_CREATE_FLAG_RC, (u64)(long long)rc);
    if (rc != 0)
        return abort_frame(44, rc);
    {
        static const u64 b36_prio[2] = { PRIO_MID, PRIO_LO };
        for (k = 0; k < 2; k++) {
            /* No joinable flag: class 37. Each thread pauses for
             * GATE_US first, so both are released well after the set
             * below. */
            rc = spawn(17 + k, (const void *)&t36, k, b36_prio[k], 0);
            put(B36_CREATE_THREAD_RC_0 + k, (u64)(long long)rc);
            if (rc != 0)
                return abort_frame(45, rc);
            pause_us(PAUSE_US);
        }
    }
    rc = ef_set(id_w7, B36_BIT);         /* the single bit, set once */
    put(B36_SET_RC, (u64)(long long)rc);
    need(46, rc);
    put(B36_REPORTED_0, wait_report(&reported36[0]));
    put(B36_REPORTED_1, wait_report(&reported36[1]));
    pause_us(PAUSE_US * 4);
    record_get(id_w7, B36_VALUE_AFTER, B36_GET_RC, 47);
    rc = ef_destroy(id_w7);
    put(B36_DESTROY_RC, (u64)(long long)rc);
    need(48, rc);

    write_result_frame();
    return 0;
}
