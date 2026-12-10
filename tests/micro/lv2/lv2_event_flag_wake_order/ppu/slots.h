/* Frame slot layout of lv2_event_flag_wake_order.
 *
 * The payload is an array of CGEF_SLOT_COUNT big-endian 8-byte slots.
 * Slot i covers payload bytes [8 * i, 8 * i + 8). Every result of the
 * probe, and of every thread it creates, has one slot of its own: no
 * slot is shared or reused between cases or threads.
 *
 * CGEF_SLOT_LIST(X) names each slot and gives its index; ppu/main.c
 * places its results by these names, and host_check.c checks the
 * layout against the manifest's result region. Keep the index column
 * dense and strictly increasing from 0, and keep each _0.._n run
 * contiguous: a thread indexes its run by its own number.
 */

#ifndef CGEF_SLOTS_H
#define CGEF_SLOTS_H

#define CGEF_SLOT_BYTES 8

/* The size of the manifest's [observe] "result" region. host_check.c
 * checks that the slots fill exactly this many bytes. */
#define CGEF_RESULT_REGION_BYTES 1336

#define CGEF_SLOT_LIST(X)                                             \
    /* header */                                                      \
    X(B_FAIL_STEP,                   0)                               \
    X(B_FAIL_RC,                     1)                               \
    X(B_SENTINEL_COUNT,              2)                               \
    /* class 29: an AND waiter filled one bit per set */              \
    X(B29_CREATE_FLAG_RC,            3)                               \
    X(B29_CREATE_THREAD_RC,          4)                               \
    X(B29_SET1_RC,                   5)                               \
    X(B29_DONE_AFTER_SET1,           6)                               \
    X(B29_SET2_RC,                   7)                               \
    X(B29_DONE_AFTER_SET2,           8)                               \
    X(B29_SET3_RC,                   9)                               \
    X(B29_DONE_AFTER_SET3,          10)                               \
    X(B29_WAIT_RC,                  11)                               \
    X(B29_WAIT_RES,                 12)                               \
    X(B29_VALUE_AFTER_WAKE,         13)                               \
    X(B29_GET_RC,                   14)                               \
    X(B29_JOIN_RC,                  15)                               \
    X(B29_JOIN_VALUE,               16)                               \
    X(B29_DESTROY_RC,               17)                               \
    /* class 30: a chain of four workers of unlike priorities */       \
    X(B30_CREATE_FLAG_RC,           18)                               \
    X(B30_CREATE_THREAD_RC_0,       19)                               \
    X(B30_CREATE_THREAD_RC_1,       20)                               \
    X(B30_CREATE_THREAD_RC_2,       21)                               \
    X(B30_CREATE_THREAD_RC_3,       22)                               \
    X(B30_SET_GO_RC,                23)                               \
    X(B30_WAIT_RC_0,                24)                               \
    X(B30_WAIT_RC_1,                25)                               \
    X(B30_WAIT_RC_2,                26)                               \
    X(B30_WAIT_RC_3,                27)                               \
    X(B30_WAIT_RES_0,               28)                               \
    X(B30_WAIT_RES_1,               29)                               \
    X(B30_WAIT_RES_2,               30)                               \
    X(B30_WAIT_RES_3,               31)                               \
    X(B30_SEQ_0,                    32)                               \
    X(B30_SEQ_1,                    33)                               \
    X(B30_SEQ_2,                    34)                               \
    X(B30_SEQ_3,                    35)                               \
    X(B30_SET_RC_0,                 36)                               \
    X(B30_SET_RC_1,                 37)                               \
    X(B30_SET_RC_2,                 38)                               \
    X(B30_SET_RC_3,                 39)                               \
    X(B30_JOIN_RC_0,                40)                               \
    X(B30_JOIN_RC_1,                41)                               \
    X(B30_JOIN_RC_2,                42)                               \
    X(B30_JOIN_RC_3,                43)                               \
    X(B30_JOIN_VALUE_0,             44)                               \
    X(B30_JOIN_VALUE_1,             45)                               \
    X(B30_JOIN_VALUE_2,             46)                               \
    X(B30_JOIN_VALUE_3,             47)                               \
    X(B30_VALUE_AFTER,              48)                               \
    X(B30_GET_RC,                   49)                               \
    X(B30_DESTROY_RC,               50)                               \
    /* class 31: a repeated OR collector with the clear rule */        \
    X(B31_CREATE_FLAG_RC,           51)                               \
    X(B31_CREATE_COLLECTOR_RC,      52)                               \
    X(B31_CREATE_WORKER_RC_0,       53)                               \
    X(B31_CREATE_WORKER_RC_1,       54)                               \
    X(B31_CREATE_WORKER_RC_2,       55)                               \
    X(B31_WORKER_SET_RC_0,          56)                               \
    X(B31_WORKER_SET_RC_1,          57)                               \
    X(B31_WORKER_SET_RC_2,          58)                               \
    X(B31_WAIT_RC_0,                59)                               \
    X(B31_WAIT_RC_1,                60)                               \
    X(B31_WAIT_RC_2,                61)                               \
    X(B31_WAIT_RES_0,               62)                               \
    X(B31_WAIT_RES_1,               63)                               \
    X(B31_WAIT_RES_2,               64)                               \
    X(B31_VALUE_AFTER_0,            65)                               \
    X(B31_VALUE_AFTER_1,            66)                               \
    X(B31_VALUE_AFTER_2,            67)                               \
    X(B31_GET_RC_0,                 68)                               \
    X(B31_GET_RC_1,                 69)                               \
    X(B31_GET_RC_2,                 70)                               \
    X(B31_JOIN_COLLECTOR_RC,        71)                               \
    X(B31_JOIN_COLLECTOR_VALUE,     72)                               \
    X(B31_JOIN_WORKER_RC_0,         73)                               \
    X(B31_JOIN_WORKER_RC_1,         74)                               \
    X(B31_JOIN_WORKER_RC_2,         75)                               \
    X(B31_JOIN_WORKER_VALUE_0,      76)                               \
    X(B31_JOIN_WORKER_VALUE_1,      77)                               \
    X(B31_JOIN_WORKER_VALUE_2,      78)                               \
    X(B31_DESTROY_RC,               79)                               \
    /* class 32: wake order under the priority protocol */             \
    X(B32_CREATE_FLAG_RC,           80)                               \
    X(B32_CREATE_WAITER_RC_0,       81)                               \
    X(B32_CREATE_WAITER_RC_1,       82)                               \
    X(B32_CREATE_WAITER_RC_2,       83)                               \
    X(B32_SET_RC_0,                 84)                               \
    X(B32_SET_RC_1,                 85)                               \
    X(B32_SET_RC_2,                 86)                               \
    X(B32_RECV_0,                   87)                               \
    X(B32_RECV_1,                   88)                               \
    X(B32_RECV_2,                   89)                               \
    X(B32_WAIT_RC_0,                90)                               \
    X(B32_WAIT_RC_1,                91)                               \
    X(B32_WAIT_RC_2,                92)                               \
    X(B32_WAIT_RES_0,               93)                               \
    X(B32_WAIT_RES_1,               94)                               \
    X(B32_WAIT_RES_2,               95)                               \
    X(B32_VALUE_AFTER_0,            96)                               \
    X(B32_VALUE_AFTER_1,            97)                               \
    X(B32_VALUE_AFTER_2,            98)                               \
    X(B32_GET_RC_0,                 99)                               \
    X(B32_GET_RC_1,                100)                               \
    X(B32_GET_RC_2,                101)                               \
    X(B32_JOIN_RC_0,               102)                               \
    X(B32_JOIN_RC_1,               103)                               \
    X(B32_JOIN_RC_2,               104)                               \
    X(B32_JOIN_VALUE_0,            105)                               \
    X(B32_JOIN_VALUE_1,            106)                               \
    X(B32_JOIN_VALUE_2,            107)                               \
    X(B32_DESTROY_RC,              108)                               \
    /* class 33: the same arrangement under the FIFO protocol */       \
    X(B33_CREATE_FLAG_RC,          109)                               \
    X(B33_CREATE_WAITER_RC_0,      110)                               \
    X(B33_CREATE_WAITER_RC_1,      111)                               \
    X(B33_CREATE_WAITER_RC_2,      112)                               \
    X(B33_SET_RC_0,                113)                               \
    X(B33_SET_RC_1,                114)                               \
    X(B33_SET_RC_2,                115)                               \
    X(B33_RECV_0,                  116)                               \
    X(B33_RECV_1,                  117)                               \
    X(B33_RECV_2,                  118)                               \
    X(B33_WAIT_RC_0,               119)                               \
    X(B33_WAIT_RC_1,               120)                               \
    X(B33_WAIT_RC_2,               121)                               \
    X(B33_WAIT_RES_0,              122)                               \
    X(B33_WAIT_RES_1,              123)                               \
    X(B33_WAIT_RES_2,              124)                               \
    X(B33_VALUE_AFTER_0,           125)                               \
    X(B33_VALUE_AFTER_1,           126)                               \
    X(B33_VALUE_AFTER_2,           127)                               \
    X(B33_GET_RC_0,                128)                               \
    X(B33_GET_RC_1,                129)                               \
    X(B33_GET_RC_2,                130)                               \
    X(B33_JOIN_RC_0,               131)                               \
    X(B33_JOIN_RC_1,               132)                               \
    X(B33_JOIN_RC_2,               133)                               \
    X(B33_JOIN_VALUE_0,            134)                               \
    X(B33_JOIN_VALUE_1,            135)                               \
    X(B33_JOIN_VALUE_2,            136)                               \
    X(B33_DESTROY_RC,              137)                               \
    /* classes 34, 35 and 37: a cancel with two parked waiters */      \
    X(B34_CREATE_FLAG_RC,          138)                               \
    X(B34_CREATE_WAITER_RC_0,      139)                               \
    X(B34_CREATE_WAITER_RC_1,      140)                               \
    X(B34_CANCEL_RC,               141)                               \
    X(B34_CANCEL_COUNT,            142)                               \
    X(B35_VALUE_AFTER_CANCEL,      143)                               \
    X(B35_GET_RC,                  144)                               \
    X(B34_WAIT_RC_0,               145)                               \
    X(B34_WAIT_RC_1,               146)                               \
    X(B34_RES_WORD_0,              147)                               \
    X(B34_RES_WORD_1,              148)                               \
    X(B34_REPORTED_0,              149)                               \
    X(B34_REPORTED_1,              150)                               \
    X(B34_RESCUE_USED,             151)                               \
    X(B34_RESCUE_SET_RC,           152)                               \
    X(B34_DESTROY_RC,              153)                               \
    /* classes 36 and 37: two trywaiting threads, one bit */           \
    X(B36_CREATE_FLAG_RC,          154)                               \
    X(B36_CREATE_THREAD_RC_0,      155)                               \
    X(B36_CREATE_THREAD_RC_1,      156)                               \
    X(B36_SET_RC,                  157)                               \
    X(B36_TRYWAIT_RC_0,            158)                               \
    X(B36_TRYWAIT_RC_1,            159)                               \
    X(B36_RES_WORD_0,              160)                               \
    X(B36_RES_WORD_1,              161)                               \
    X(B36_REPORTED_0,              162)                               \
    X(B36_REPORTED_1,              163)                               \
    X(B36_VALUE_AFTER,             164)                               \
    X(B36_GET_RC,                  165)                               \
    X(B36_DESTROY_RC,              166)

enum cgef_slot {
#define CGEF_SLOT_ENUM(name, index) name = (index),
    CGEF_SLOT_LIST(CGEF_SLOT_ENUM)
#undef CGEF_SLOT_ENUM
    CGEF_SLOT_COUNT = 167
};

#define CGEF_RESULT_BYTES (CGEF_SLOT_COUNT * CGEF_SLOT_BYTES)

/* The slot sentinel: a payload slot no thread wrote. Just before the
 * main thread writes the frame it counts the slots that still hold it
 * and records that count in B_SENTINEL_COUNT. */
#define CGEF_SLOT_SENTINEL 0x5C1F5C1F5C1F5C1FULL

/* The output-word sentinels, distinct from CGEF_SLOT_SENTINEL so that
 * "the kernel did not write this output word" and "no thread filled
 * this slot" never look alike. */
#define CGEF_OUT_SENTINEL64 0xA5A5A5A5A5A5A5A5ULL
#define CGEF_OUT_SENTINEL32 0xA5A5A5A5U

/* A slot whose call the run did not need to make (the rescue set of
 * class 34 on a healthy run). */
#define CGEF_SLOT_NOT_NEEDED 0x4E4F544E45454445ULL /* "NOTNEEDE" */

#endif /* CGEF_SLOTS_H */
