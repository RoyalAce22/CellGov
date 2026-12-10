/* PPU program: the two LV2 process queries
 * sys_process_get_number_of_object (12) and _sys_process_get_paramsfo
 * (30).
 *
 * The primordial thread creates one kernel object at a time and takes a
 * full snapshot of the per-class object counts after each create and
 * after each destroy, so that the host can see which class an object
 * lands in, by how much its count moves, whether a dependent object
 * moves the class of the object it depends on, and whether each destroy
 * gives the count back. A snapshot is, for every one of the 24 class
 * ids the reference console answers, the call's answer and the full
 * 8-byte count it wrote, the output preset to the byte sentinel 0xA5
 * first so that "not written" is visible.
 *
 * The program creates no other thread, no SPU thread group and no
 * process, and it ends by returning from main. Every object it makes is
 * destroyed and the one file it opens is closed before the frame.
 *
 * Every 64-bit value the program needs comes from initialized memory or
 * from a byte fill, so no code of this file builds a 64-bit constant
 * with lis / sldi 16 / ori, which the console's ELF would keep as sldi
 * and the booted ELF would hold as slwi. The two sentinels are byte
 * fills (memset of 0x5A and 0xA5); every attribute block is initialized
 * memory, because fields assigned one at a time let the compiler merge
 * two 32-bit fields into one 64-bit store built that way; the class ids,
 * the attribute fields and the event port name are 32-bit values. The
 * build reports no site to rewrite: the one rldicr of shift 16 in the
 * image is inside the toolchain's memset, where the source and the
 * target register differ, so the rewrite does not match it and both
 * ELFs hold the same word.
 *
 * ppu/layout.h names every result slot; host_check.c proves the slots
 * tile the payload. The payload is LPO_RESULT_BYTES = 11432 bytes.
 */

#include <string.h>

#include <sys/process.h>

#include "cgov_out.h"
#include "cgov_lv2.h"
#include "cgov_ppu.h"

#include "layout.h"

SYS_PROCESS_PARAM(1001, 0x10000)

/* _sys_process_get_paramsfo, the PARAM.SFO query; it takes one argument,
 * the output buffer, and no size. cgov_lv2_syscalls.h has no name for
 * this number [PS3DEVWIKI-LV2-SYSCALLS]. */
#define LPO_SC_GET_PARAMSFO 30

/* An unreached frame slot holds 0x5A5A5A5A5A5A5A5A, an unwritten kernel
 * output 0xA5A5A5A5(A5A5A5A5); both come from a byte fill. */
#define LPO_FRAME_SENTINEL_BYTE 0x5A
#define LPO_OUT_SENTINEL_BYTE   0xA5

/* Attribute-block fields [cellgov_ps3_abi lv2::sync]: protocol 1 wakes
 * in park order (FIFO), pshared 0x200 is not process shared, recursive
 * 0x20 is not recursive, adaptive 0x2000 is not adaptive, the event
 * flag type 0x10000 admits one waiter, and the event queue type 1 is a
 * queue PPU threads receive from. */
#define LPO_PROTOCOL_FIFO   1u
#define LPO_PSHARED_NONE    0x200u
#define LPO_NOT_RECURSIVE   0x20u
#define LPO_NOT_ADAPTIVE    0x2000u
#define LPO_EVFLAG_TYPE     0x10000u
#define LPO_EVQ_TYPE_PPU    1u
#define LPO_EVQ_DEPTH       4u
#define LPO_EVENT_PORT_LOCAL 1u
/* The port name may be any value. */
#define LPO_EVENT_PORT_NAME 0x0E0E0E0Eu

/* A file every 4.93 firmware ships; flags 0 opens it for reading only. */
static const char lpo_path[] = "/dev_flash/sys/external/liblv2.sprx";
#define LPO_OPEN_RDONLY 0u
#define LPO_OPEN_MODE   0u

/* The class ids sys_process_get_number_of_object answers on the
 * reference console, in the order a snapshot stores them. The kernel
 * names its classes by the id it gives an object of that class: event
 * port 0x0E, timer 0x11, file descriptor 0x73, mutex 0x85, cond 0x86,
 * rwlock 0x88, event queue 0x8D, lwmutex 0x95, semaphore 0x96, lwcond
 * 0x97, event flag 0x98 [cellgov_ps3_abi lv2::process]. */
static const unsigned char lpo_class_ids[LPO_CLASSES] = {
    0x08, 0x0A, 0x0B, 0x0E, 0x11, 0x21, 0x22, 0x23,
    0x24, 0x41, 0x42, 0x43, 0x44, 0x45, 0x65, 0x73,
    0x85, 0x86, 0x88, 0x8D, 0x95, 0x96, 0x97, 0x98
};

struct lpo_mutex_attr {         /* 40 bytes */
    unsigned int protocol;      /*  0 */
    unsigned int recursive;     /*  4 */
    unsigned int pshared;       /*  8 */
    unsigned int adaptive;      /* 12 */
    unsigned long long ipc_key; /* 16 */
    unsigned int flags;         /* 24 */
    unsigned int pad;           /* 28 */
    char name[8];               /* 32 */
};

struct lpo_cond_attr {          /* 24 bytes */
    unsigned int pshared;       /*  0 */
    unsigned int flags;         /*  4 */
    unsigned long long ipc_key; /*  8 */
    char name[8];               /* 16 */
};

struct lpo_sync_attr {          /* 32 bytes: rwlock, semaphore, event flag */
    unsigned int protocol;      /*  0 */
    unsigned int pshared;       /*  4 */
    unsigned long long ipc_key; /*  8 */
    unsigned int flags;         /* 16 */
    unsigned int type;          /* 20 */
    char name[8];               /* 24 */
};

struct lpo_evq_attr {           /* 16 bytes */
    unsigned int protocol;      /*  0 */
    unsigned int type;          /*  4 */
    char name[8];               /*  8 */
};

/* The attribute blocks are the sizes the kernel takes. */
typedef char lpo_assert_mutex_attr[(sizeof(struct lpo_mutex_attr) == 40) ? 1 : -1];
typedef char lpo_assert_cond_attr[(sizeof(struct lpo_cond_attr) == 24) ? 1 : -1];
typedef char lpo_assert_sync_attr[(sizeof(struct lpo_sync_attr) == 32) ? 1 : -1];
typedef char lpo_assert_evq_attr[(sizeof(struct lpo_evq_attr) == 16) ? 1 : -1];

static volatile unsigned char result_buf[LPO_RESULT_BYTES] __attribute__((aligned(128)));

CGOV_DEFINE_PUT(result_buf)

static void put_at(unsigned int off, u64 v)
{
    put(off / 8u, v);
}

/* The kernel's outputs, each in storage of its own so that an output a
 * create never wrote still holds the sentinel when it is recorded. */
static volatile unsigned int lpo_id_out[LPO_IDS] __attribute__((aligned(8)));
static volatile unsigned long long lpo_count_out __attribute__((aligned(8)));
static volatile unsigned char lpo_psfo_buf[LPO_PSFO_BYTES] __attribute__((aligned(16)));

/* Set for an object whose create answered 0, so that its destroy runs
 * and a destroy with no object behind it does not. */
static unsigned char lpo_live[LPO_IDS];

static u64 lpo_fail_step;
static u64 lpo_fail_rc;

static void note_fail(u64 step, u64 rc)
{
    if (lpo_fail_step == 0) {
        lpo_fail_step = step;
        lpo_fail_rc = rc;
    }
}

/* Records a call's answer in full, and names it as the failed step when
 * it is not 0. */
static u64 record(unsigned int rc_slot, u64 rc)
{
    put_at(LPO_OFF_RC + 8u * rc_slot, rc);
    if (rc != 0)
        note_fail((u64)rc_slot + 1u, rc);
    return rc;
}

/* The same, for a call a class expects may be refused. */
static u64 record_answer(unsigned int rc_slot, u64 rc)
{
    put_at(LPO_OFF_RC + 8u * rc_slot, rc);
    return rc;
}

/* A call a class did not take. */
static void record_skip(unsigned int rc_slot)
{
    put_at(LPO_OFF_RC + 8u * rc_slot, LPO_SKIP);
}

static void record_id(unsigned int id_slot)
{
    put_at(LPO_OFF_ID + 8u * id_slot, (u64)lpo_id_out[id_slot]);
}

/* A create: records its answer and its output word, and marks the
 * object live when the answer is 0. */
static u64 created(unsigned int rc_slot, unsigned int id_slot, u64 rc)
{
    record(rc_slot, rc);
    record_id(id_slot);
    if (rc == 0)
        lpo_live[id_slot] = 1;
    return rc;
}

static u64 id_ptr(unsigned int id_slot)
{
    return (u64)(unsigned long)&lpo_id_out[id_slot];
}

/* One full snapshot: for every answered class id, the call's answer and
 * the 8 bytes it wrote. */
static void snapshot(unsigned int sn)
{
    unsigned int ci;

    for (ci = 0; ci < LPO_CLASSES; ci++) {
        u64 rc;

        memset((void *)&lpo_count_out, LPO_OUT_SENTINEL_BYTE,
               sizeof(lpo_count_out));
        rc = sc(SYS_PROCESS_GET_NUMBER_OF_OBJECT,
                (u64)lpo_class_ids[ci],
                (u64)(unsigned long)&lpo_count_out, 0, 0);
        put_at(LPO_SNAP_RC(sn, ci), rc);
        put_at(LPO_SNAP_COUNT(sn, ci), lpo_count_out);
        if (rc != 0)
            note_fail(LPO_STEP_SNAP(sn, ci), rc);
    }
}

/* A snapshot a class did not take. */
static void snapshot_skip(unsigned int sn)
{
    unsigned int ci;

    for (ci = 0; ci < LPO_CLASSES; ci++) {
        put_at(LPO_SNAP_RC(sn, ci), LPO_SKIP);
        put_at(LPO_SNAP_COUNT(sn, ci), LPO_SKIP);
    }
}

/* A destroy that takes the object id alone. */
static void destroy1(unsigned int rc_slot, u64 num, unsigned int id_slot)
{
    if (lpo_live[id_slot]) {
        if (record(rc_slot, sc(num, (u64)lpo_id_out[id_slot], 0, 0, 0)) == 0)
            lpo_live[id_slot] = 0;
    } else {
        record_skip(rc_slot);
    }
}

/* A destroy that takes the object id and a mode word. */
static void destroy2(unsigned int rc_slot, u64 num, unsigned int id_slot, u64 mode)
{
    if (lpo_live[id_slot]) {
        if (record(rc_slot, sc(num, (u64)lpo_id_out[id_slot], mode, 0, 0)) == 0)
            lpo_live[id_slot] = 0;
    } else {
        record_skip(rc_slot);
    }
}

/* Every attribute block is initialized memory, one block per create, so
 * that no code builds its words: a block whose fields the program
 * assigned let the compiler merge two 32-bit fields into one 64-bit
 * store, which it built with lis / sldi 16 / ori. Each block's ipc_key
 * is 0 and its flags are 0 from the initializer, and each name is six
 * characters, its terminator and a zero pad byte. */
static struct lpo_mutex_attr lpo_mutex_attr_blk = {
    LPO_PROTOCOL_FIFO, LPO_NOT_RECURSIVE, LPO_PSHARED_NONE,
    LPO_NOT_ADAPTIVE, 0, 0, 0, "lpomtx"
};
static struct lpo_cond_attr lpo_cond_attr_blk = {
    LPO_PSHARED_NONE, 0, 0, "lpocnd"
};
static struct lpo_sync_attr lpo_rwlock_attr_blk = {
    LPO_PROTOCOL_FIFO, LPO_PSHARED_NONE, 0, 0, 0, "lporwl"
};
static struct lpo_sync_attr lpo_sem_attr_blk = {
    LPO_PROTOCOL_FIFO, LPO_PSHARED_NONE, 0, 0, 0, "lposem"
};
static struct lpo_sync_attr lpo_evflag_attr_blk = {
    LPO_PROTOCOL_FIFO, LPO_PSHARED_NONE, 0, 0, LPO_EVFLAG_TYPE, "lpoevf"
};
static struct lpo_evq_attr lpo_evq_attr_blk = {
    LPO_PROTOCOL_FIFO, LPO_EVQ_TYPE_PPU, "lpoevq"
};

/* The light objects' user control blocks: 32 bytes for an lwmutex and 8
 * for an lwcond, each aligned to 8 and zero from its initializer. */
static unsigned long long lpo_lwmutex_ucb[4] = { 0, 0, 0, 0 };
static unsigned long long lpo_lwcond_ucb[1] = { 0 };
static unsigned long long lpo_lwmutex_ucb_c11[4] = { 0, 0, 0, 0 };
static unsigned long long lpo_lwcond_ucb_c11[1] = { 0 };

/* Classes 13 and 14: the PARAM.SFO query with a valid buffer, every byte
 * of which is recorded, and with a null pointer. Neither makes an
 * object, so the pair may run anywhere. */
static void paramsfo_calls(void)
{
    unsigned int i;
    u64 rc;

    memset((void *)lpo_psfo_buf, LPO_OUT_SENTINEL_BYTE, sizeof(lpo_psfo_buf));
    rc = sc(LPO_SC_GET_PARAMSFO, (u64)(unsigned long)lpo_psfo_buf, 0, 0, 0);
    put_at(LPO_OFF_PSFO_RC, rc);
    if (rc != 0)
        note_fail(LPO_STEP_PSFO_VALID, rc);
    for (i = 0; i < LPO_PSFO_BYTES; i++)
        result_buf[LPO_OFF_PSFO_BUF + i] = lpo_psfo_buf[i];

    /* A null output pointer: the answer is recorded, and a refusal here
     * is not a failed step. */
    rc = sc(LPO_SC_GET_PARAMSFO, 0, 0, 0, 0);
    put_at(LPO_OFF_PSFO_RC + 8u, rc);
}

/* Counts the slots that still hold the frame sentinel where a value was
 * expected: every slot but this one, which is written last. */
static u64 sentinel_slots_left(void)
{
    u64 left = 0;
    unsigned int off;

    for (off = 0; off < LPO_RESULT_BYTES; off += 8u) {
        unsigned int i;
        unsigned int all = 1;

        if (off == LPO_OFF_SENTINEL_LEFT)
            continue;
        for (i = 0; i < 8u; i++) {
            if (result_buf[off + i] != LPO_FRAME_SENTINEL_BYTE) {
                all = 0;
                break;
            }
        }
        if (all)
            left++;
    }
    return left;
}

int main(void)
{
    u64 rc_first_c11;

    /* Preset every slot of the payload and every kernel output word. */
    memset((void *)result_buf, LPO_FRAME_SENTINEL_BYTE, sizeof(result_buf));
    memset((void *)lpo_id_out, LPO_OUT_SENTINEL_BYTE, sizeof(lpo_id_out));
    memset(lpo_live, 0, sizeof(lpo_live));
    lpo_fail_step = 0;
    lpo_fail_rc = 0;

    put_at(LPO_OFF_NSNAP, LPO_SNAPS);
    put_at(LPO_OFF_NCLASS, LPO_CLASSES);
    put_at(LPO_OFF_NRC, LPO_RCS);
    put_at(LPO_OFF_NID, LPO_IDS);
    put_at(LPO_OFF_PSFO_LEN, LPO_PSFO_BYTES);

    /* Class 1: before the test creates any kernel object. */
    snapshot(LPO_SNAP_BASE);

    /* Class 2: a timer. */
    created(LPO_RC_TIMER_CREATE, LPO_ID_TIMER,
            sc(SYS_TIMER_CREATE, id_ptr(LPO_ID_TIMER), 0, 0, 0));
    snapshot(LPO_SNAP_TIMER);

    /* Class 3: a read-only open of a file the firmware ships. */
    created(LPO_RC_FS_OPEN, LPO_ID_FD,
            (u64)cgov_sc(SYS_FS_OPEN, (u64)(unsigned long)lpo_path,
                         LPO_OPEN_RDONLY, id_ptr(LPO_ID_FD), LPO_OPEN_MODE,
                         0, 0, 0, 0));
    snapshot(LPO_SNAP_FD);

    /* Class 4: a local event port. */
    created(LPO_RC_EVENT_PORT_CREATE, LPO_ID_EVENT_PORT,
            sc(SYS_EVENT_PORT_CREATE, id_ptr(LPO_ID_EVENT_PORT),
               LPO_EVENT_PORT_LOCAL, LPO_EVENT_PORT_NAME, 0));
    snapshot(LPO_SNAP_EVENT_PORT);

    /* Class 5: an rwlock. */
    created(LPO_RC_RWLOCK_CREATE, LPO_ID_RWLOCK,
            sc(SYS_RWLOCK_CREATE, id_ptr(LPO_ID_RWLOCK),
               (u64)(unsigned long)&lpo_rwlock_attr_blk, 0, 0));
    snapshot(LPO_SNAP_RWLOCK);

    /* Class 6: a cond on a live mutex. The mutex create is not a
     * recorded class, so the snapshot follows the cond create alone,
     * with the mutex alive. */
    created(LPO_RC_MUTEX_CREATE_C6, LPO_ID_MUTEX_C6,
            sc(SYS_MUTEX_CREATE, id_ptr(LPO_ID_MUTEX_C6),
               (u64)(unsigned long)&lpo_mutex_attr_blk, 0, 0));
    created(LPO_RC_COND_CREATE, LPO_ID_COND,
            sc(SYS_COND_CREATE, id_ptr(LPO_ID_COND),
               (u64)lpo_id_out[LPO_ID_MUTEX_C6],
               (u64)(unsigned long)&lpo_cond_attr_blk, 0));
    snapshot(LPO_SNAP_COND);

    /* Class 7: an lwmutex. */
    created(LPO_RC_LWMUTEX_CREATE, LPO_ID_LWMUTEX,
            (u64)cgov_sc(SYS_LWMUTEX_CREATE, id_ptr(LPO_ID_LWMUTEX),
                         LPO_PROTOCOL_FIFO,
                         (u64)(unsigned long)lpo_lwmutex_ucb, 0, 0, 0, 0, 0));
    snapshot(LPO_SNAP_LWMUTEX);

    /* Class 8: an lwcond on that live lwmutex. */
    created(LPO_RC_LWCOND_CREATE, LPO_ID_LWCOND,
            (u64)cgov_sc(SYS_LWCOND_CREATE, id_ptr(LPO_ID_LWCOND),
                         (u64)lpo_id_out[LPO_ID_LWMUTEX],
                         (u64)(unsigned long)lpo_lwcond_ucb, 0, 0, 0, 0, 0));
    snapshot(LPO_SNAP_LWCOND);

    /* Class 9: each give-back alone, dependents first. */
    destroy1(LPO_RC_LWCOND_DESTROY, SYS_LWCOND_DESTROY, LPO_ID_LWCOND);
    snapshot(LPO_SNAP_D_LWCOND);
    destroy1(LPO_RC_LWMUTEX_DESTROY, SYS_LWMUTEX_DESTROY, LPO_ID_LWMUTEX);
    snapshot(LPO_SNAP_D_LWMUTEX);
    destroy1(LPO_RC_COND_DESTROY, SYS_COND_DESTROY, LPO_ID_COND);
    snapshot(LPO_SNAP_D_COND);
    destroy1(LPO_RC_MUTEX_DESTROY_C6, SYS_MUTEX_DESTROY, LPO_ID_MUTEX_C6);
    snapshot(LPO_SNAP_D_MUTEX_C6);
    destroy1(LPO_RC_RWLOCK_DESTROY, SYS_RWLOCK_DESTROY, LPO_ID_RWLOCK);
    snapshot(LPO_SNAP_D_RWLOCK);
    destroy1(LPO_RC_EVENT_PORT_DESTROY, SYS_EVENT_PORT_DESTROY,
             LPO_ID_EVENT_PORT);
    snapshot(LPO_SNAP_D_EVENT_PORT);
    destroy1(LPO_RC_FS_CLOSE, SYS_FS_CLOSE, LPO_ID_FD);
    snapshot(LPO_SNAP_D_FD);
    destroy1(LPO_RC_TIMER_DESTROY, SYS_TIMER_DESTROY, LPO_ID_TIMER);
    snapshot(LPO_SNAP_D_TIMER);

    /* Class 10: a mutex, a semaphore, an event flag and a local event
     * queue, one object at a time with nothing else alive. */
    created(LPO_RC_MUTEX_CREATE_C10, LPO_ID_MUTEX_C10,
            sc(SYS_MUTEX_CREATE, id_ptr(LPO_ID_MUTEX_C10),
               (u64)(unsigned long)&lpo_mutex_attr_blk, 0, 0));
    snapshot(LPO_SNAP_C_MUTEX_C10);
    destroy1(LPO_RC_MUTEX_DESTROY_C10, SYS_MUTEX_DESTROY, LPO_ID_MUTEX_C10);
    snapshot(LPO_SNAP_D_MUTEX_C10);

    created(LPO_RC_SEM_CREATE, LPO_ID_SEM,
            sc(SYS_SEMAPHORE_CREATE, id_ptr(LPO_ID_SEM),
               (u64)(unsigned long)&lpo_sem_attr_blk, 0, 1));
    snapshot(LPO_SNAP_C_SEM);
    destroy1(LPO_RC_SEM_DESTROY, SYS_SEMAPHORE_DESTROY, LPO_ID_SEM);
    snapshot(LPO_SNAP_D_SEM);

    created(LPO_RC_EVFLAG_CREATE, LPO_ID_EVFLAG,
            sc(SYS_EVENT_FLAG_CREATE, id_ptr(LPO_ID_EVFLAG),
               (u64)(unsigned long)&lpo_evflag_attr_blk, 0, 0));
    snapshot(LPO_SNAP_C_EVFLAG);
    destroy1(LPO_RC_EVFLAG_DESTROY, SYS_EVENT_FLAG_DESTROY, LPO_ID_EVFLAG);
    snapshot(LPO_SNAP_D_EVFLAG);

    /* A key of 0 with a small positive depth makes a queue local to the
     * process; the destroy passes mode 0. */
    created(LPO_RC_EVQ_CREATE, LPO_ID_EVQ,
            sc(SYS_EVENT_QUEUE_CREATE, id_ptr(LPO_ID_EVQ),
               (u64)(unsigned long)&lpo_evq_attr_blk, 0, LPO_EVQ_DEPTH));
    snapshot(LPO_SNAP_C_EVQ);
    destroy2(LPO_RC_EVQ_DESTROY, SYS_EVENT_QUEUE_DESTROY, LPO_ID_EVQ, 0);
    snapshot(LPO_SNAP_D_EVQ);

    /* Class 11: an lwmutex destroyed while an lwcond created on it still
     * lives. The two creates make no recorded class, so neither takes a
     * snapshot. */
    created(LPO_RC_LWMUTEX_CREATE_C11, LPO_ID_LWMUTEX_C11,
            (u64)cgov_sc(SYS_LWMUTEX_CREATE, id_ptr(LPO_ID_LWMUTEX_C11),
                         LPO_PROTOCOL_FIFO,
                         (u64)(unsigned long)lpo_lwmutex_ucb_c11,
                         0, 0, 0, 0, 0));
    created(LPO_RC_LWCOND_CREATE_C11, LPO_ID_LWCOND_C11,
            (u64)cgov_sc(SYS_LWCOND_CREATE, id_ptr(LPO_ID_LWCOND_C11),
                         (u64)lpo_id_out[LPO_ID_LWMUTEX_C11],
                         (u64)(unsigned long)lpo_lwcond_ucb_c11,
                         0, 0, 0, 0, 0));

    /* The first destroy may be refused; that is a recorded answer. */
    if (lpo_live[LPO_ID_LWMUTEX_C11]) {
        rc_first_c11 = record_answer(LPO_RC_LWMUTEX_DESTROY_C11_1,
                                     sc(SYS_LWMUTEX_DESTROY,
                                        (u64)lpo_id_out[LPO_ID_LWMUTEX_C11],
                                        0, 0, 0));
        if (rc_first_c11 == 0)
            lpo_live[LPO_ID_LWMUTEX_C11] = 0;
    } else {
        record_skip(LPO_RC_LWMUTEX_DESTROY_C11_1);
        rc_first_c11 = LPO_SKIP;
    }
    snapshot(LPO_SNAP_C11_D_LWMUTEX_1);

    destroy1(LPO_RC_LWCOND_DESTROY_C11, SYS_LWCOND_DESTROY, LPO_ID_LWCOND_C11);
    snapshot(LPO_SNAP_C11_D_LWCOND);

    if (rc_first_c11 != 0 && lpo_live[LPO_ID_LWMUTEX_C11]) {
        destroy1(LPO_RC_LWMUTEX_DESTROY_C11_2, SYS_LWMUTEX_DESTROY,
                 LPO_ID_LWMUTEX_C11);
        snapshot(LPO_SNAP_C11_D_LWMUTEX_2);
    } else {
        record_skip(LPO_RC_LWMUTEX_DESTROY_C11_2);
        snapshot_skip(LPO_SNAP_C11_D_LWMUTEX_2);
    }

    /* Classes 13 and 14: the PARAM.SFO query. */
    paramsfo_calls();

    /* Class 12: every object the test made is gone. */
    snapshot(LPO_SNAP_FINAL);

    put_at(LPO_OFF_FAIL_STEP, lpo_fail_step);
    put_at(LPO_OFF_FAIL_RC, lpo_fail_rc);
    put_at(LPO_OFF_SENTINEL_LEFT, sentinel_slots_left());

    cgov_write_frame(result_buf, LPO_RESULT_BYTES);
    return 0;
}
