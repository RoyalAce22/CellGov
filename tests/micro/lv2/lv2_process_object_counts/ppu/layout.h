/* Result-frame slot layout of lv2_process_object_counts.
 *
 * Every result of the test has one slot of its own: no slot is shared
 * and none is reused. A slot is 8 bytes, written big-endian, and the
 * payload is nothing but slots, so host_check.c can prove that the
 * offsets below tile the payload exactly. ppu/main.c places every
 * result through these macros, and host_check.c checks them with the
 * same header (see its header comment for the command).
 *
 * The payload:
 *   LPO_OFF_FAIL_STEP      the first step that failed (0 = none)
 *   LPO_OFF_FAIL_RC        that step's return code
 *   LPO_OFF_SENTINEL_LEFT  slots that still hold the frame sentinel
 *   LPO_OFF_NSNAP          snapshots in the payload (LPO_SNAPS)
 *   LPO_OFF_NCLASS         class ids per snapshot (LPO_CLASSES)
 *   LPO_OFF_NRC            call slots (LPO_RCS)
 *   LPO_OFF_NID            kernel-object output words (LPO_IDS)
 *   LPO_OFF_PSFO_LEN       bytes of the PARAM.SFO buffer (LPO_PSFO_BYTES)
 *   LPO_OFF_RC    + 8 * k  the return code of call k (enum lpo_rc_slot)
 *   LPO_OFF_ID    + 8 * k  output word k, zero-extended (enum lpo_id_slot)
 *   LPO_OFF_PSFO_RC        the answer of call 30 with a valid buffer
 *   LPO_OFF_PSFO_RC + 8    the answer of call 30 with a null pointer
 *   LPO_OFF_PSFO_BUF       LPO_PSFO_BYTES bytes of that buffer
 *   LPO_SNAP_RC(s, c)      snapshot s: the answer for class id c
 *   LPO_SNAP_COUNT(s, c)   snapshot s: the count written for class id c
 *
 * A slot a run did not reach keeps the frame sentinel
 * 0x5A5A5A5A5A5A5A5A; a slot a class did not take holds LPO_SKIP.
 */

#ifndef LPO_LAYOUT_H
#define LPO_LAYOUT_H

/* The class ids sys_process_get_number_of_object answers, in the order
 * every snapshot stores them. ppu/main.c holds the same list. */
#define LPO_CLASSES 24u

/* One snapshot per entry of enum lpo_snap. */
#define LPO_SNAPS 28u

#define LPO_RCS 29u
#define LPO_IDS 14u

/* Larger than any output call 30 could write, so that how far it wrote
 * is visible. */
#define LPO_PSFO_BYTES 256u

#define LPO_SKIP 0x5C1F5C1Fu

#define LPO_OFF_FAIL_STEP     0u
#define LPO_OFF_FAIL_RC       8u
#define LPO_OFF_SENTINEL_LEFT 16u
#define LPO_OFF_NSNAP         24u
#define LPO_OFF_NCLASS        32u
#define LPO_OFF_NRC           40u
#define LPO_OFF_NID           48u
#define LPO_OFF_PSFO_LEN      56u
#define LPO_OFF_RC            64u
#define LPO_OFF_ID            (LPO_OFF_RC + 8u * LPO_RCS)
#define LPO_OFF_PSFO_RC       (LPO_OFF_ID + 8u * LPO_IDS)
#define LPO_OFF_PSFO_BUF      (LPO_OFF_PSFO_RC + 16u)
#define LPO_OFF_SNAP          (LPO_OFF_PSFO_BUF + LPO_PSFO_BYTES)

#define LPO_SNAP_BYTES        (16u * LPO_CLASSES)
#define LPO_SNAP_RC(s, c)     (LPO_OFF_SNAP + (s) * LPO_SNAP_BYTES + (c) * 16u)
#define LPO_SNAP_COUNT(s, c)  (LPO_SNAP_RC((s), (c)) + 8u)

#define LPO_RESULT_BYTES      (LPO_OFF_SNAP + LPO_SNAPS * LPO_SNAP_BYTES)

/* One slot per call the test makes, except the two calls of number 30.
 * Step n of the failure record is slot n - 1. */
enum lpo_rc_slot {
    LPO_RC_TIMER_CREATE = 0,        /* class 2 */
    LPO_RC_FS_OPEN,                 /* class 3 */
    LPO_RC_EVENT_PORT_CREATE,       /* class 4 */
    LPO_RC_RWLOCK_CREATE,           /* class 5 */
    LPO_RC_MUTEX_CREATE_C6,         /* class 6, the cond's mutex */
    LPO_RC_COND_CREATE,             /* class 6 */
    LPO_RC_LWMUTEX_CREATE,          /* class 7 */
    LPO_RC_LWCOND_CREATE,           /* class 8 */
    LPO_RC_LWCOND_DESTROY,          /* class 9 */
    LPO_RC_LWMUTEX_DESTROY,
    LPO_RC_COND_DESTROY,
    LPO_RC_MUTEX_DESTROY_C6,
    LPO_RC_RWLOCK_DESTROY,
    LPO_RC_EVENT_PORT_DESTROY,
    LPO_RC_FS_CLOSE,
    LPO_RC_TIMER_DESTROY,
    LPO_RC_MUTEX_CREATE_C10,        /* class 10 */
    LPO_RC_MUTEX_DESTROY_C10,
    LPO_RC_SEM_CREATE,
    LPO_RC_SEM_DESTROY,
    LPO_RC_EVFLAG_CREATE,
    LPO_RC_EVFLAG_DESTROY,
    LPO_RC_EVQ_CREATE,
    LPO_RC_EVQ_DESTROY,
    LPO_RC_LWMUTEX_CREATE_C11,      /* class 11 */
    LPO_RC_LWCOND_CREATE_C11,
    LPO_RC_LWMUTEX_DESTROY_C11_1,   /* may be refused: a recorded answer */
    LPO_RC_LWCOND_DESTROY_C11,
    LPO_RC_LWMUTEX_DESTROY_C11_2,   /* LPO_SKIP when the first answered 0 */
    LPO_RC_SLOT_COUNT
};

/* The step numbers of the two calls of number 30, which have their own
 * slots; LPO_OFF_FAIL_STEP never names the null one, whose refusal a
 * class expects. */
#define LPO_STEP_PSFO_VALID (LPO_RCS + 1u)
#define LPO_STEP_PSFO_NULL  (LPO_RCS + 2u)

/* A failed snapshot query records step 1000 + 100 * snapshot + class
 * index, which no call step above can collide with. */
#define LPO_STEP_SNAP(s, c) (1000u + 100u * (s) + (c))

/* One output word per kernel object the test makes, each preset to the
 * byte sentinel 0xA5 so that "not written" is visible. */
enum lpo_id_slot {
    LPO_ID_TIMER = 0,
    LPO_ID_FD,
    LPO_ID_EVENT_PORT,
    LPO_ID_RWLOCK,
    LPO_ID_MUTEX_C6,
    LPO_ID_COND,
    LPO_ID_LWMUTEX,
    LPO_ID_LWCOND,
    LPO_ID_MUTEX_C10,
    LPO_ID_SEM,
    LPO_ID_EVFLAG,
    LPO_ID_EVQ,
    LPO_ID_LWMUTEX_C11,
    LPO_ID_LWCOND_C11,
    LPO_ID_SLOT_COUNT
};

/* One snapshot per create, destroy or close the specification names. */
enum lpo_snap {
    LPO_SNAP_BASE = 0,          /* class 1: before any create */
    LPO_SNAP_TIMER,             /* class 2 */
    LPO_SNAP_FD,                /* class 3 */
    LPO_SNAP_EVENT_PORT,        /* class 4 */
    LPO_SNAP_RWLOCK,            /* class 5 */
    LPO_SNAP_COND,              /* class 6, its mutex alive */
    LPO_SNAP_LWMUTEX,           /* class 7 */
    LPO_SNAP_LWCOND,            /* class 8 */
    LPO_SNAP_D_LWCOND,          /* class 9, one destroy each */
    LPO_SNAP_D_LWMUTEX,
    LPO_SNAP_D_COND,
    LPO_SNAP_D_MUTEX_C6,
    LPO_SNAP_D_RWLOCK,
    LPO_SNAP_D_EVENT_PORT,
    LPO_SNAP_D_FD,
    LPO_SNAP_D_TIMER,
    LPO_SNAP_C_MUTEX_C10,       /* class 10, one create and destroy each */
    LPO_SNAP_D_MUTEX_C10,
    LPO_SNAP_C_SEM,
    LPO_SNAP_D_SEM,
    LPO_SNAP_C_EVFLAG,
    LPO_SNAP_D_EVFLAG,
    LPO_SNAP_C_EVQ,
    LPO_SNAP_D_EVQ,
    LPO_SNAP_C11_D_LWMUTEX_1,   /* class 11 */
    LPO_SNAP_C11_D_LWCOND,
    LPO_SNAP_C11_D_LWMUTEX_2,   /* LPO_SKIP when the first destroy answered 0 */
    LPO_SNAP_FINAL,             /* class 12: every object gone */
    LPO_SNAP_COUNT
};

typedef char lpo_assert_rcs[(LPO_RCS == (unsigned)LPO_RC_SLOT_COUNT) ? 1 : -1];
typedef char lpo_assert_ids[(LPO_IDS == (unsigned)LPO_ID_SLOT_COUNT) ? 1 : -1];
typedef char lpo_assert_snaps[(LPO_SNAPS == (unsigned)LPO_SNAP_COUNT) ? 1 : -1];

#endif /* LPO_LAYOUT_H */
