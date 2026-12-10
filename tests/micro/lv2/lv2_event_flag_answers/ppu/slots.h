/* Frame slot layout of lv2_event_flag_answers.
 *
 * The payload is an array of CGEF_SLOT_COUNT big-endian 8-byte slots.
 * Slot i covers payload bytes [8 * i, 8 * i + 8). Every result of the
 * probe has one slot of its own: no slot is shared or reused between
 * cases.
 *
 * CGEF_SLOT_LIST(X) names each slot and gives its index; ppu/main.c
 * places its results by these names, and host_check.c checks the
 * layout against the manifest's result region. Keep the index column
 * dense and strictly increasing from 0.
 */

#ifndef CGEF_SLOTS_H
#define CGEF_SLOTS_H

#define CGEF_SLOT_BYTES 8

/* The size of the manifest's [observe] "result" region. host_check.c
 * checks that the slots fill exactly this many bytes. */
#define CGEF_RESULT_REGION_BYTES 664

#define CGEF_SLOT_LIST(X)                                             \
    /* header */                                                      \
    X(A_FAIL_STEP,                 0)                                 \
    X(A_FAIL_RC,                   1)                                 \
    X(A_SENTINEL_COUNT,            2)                                 \
    /* class 1: create with a null id output pointer */                \
    X(A_C1_CREATE_NULL_ID_RC,      3)                                 \
    /* class 2: create with a null attribute pointer; class 4 */       \
    X(A_C2_CREATE_NULL_ATTR_RC,    4)                                 \
    X(A_C2_ID_WORD,                5)                                 \
    X(A_C2_CLEANUP_DESTROY_RC,     6)                                 \
    /* class 3: create with an all-zero attribute block; class 4 */    \
    X(A_C3_CREATE_ZERO_ATTR_RC,    7)                                 \
    X(A_C3_ID_WORD,                8)                                 \
    X(A_C3_CLEANUP_DESTROY_RC,     9)                                 \
    /* class 5: a valid create with a wide initial value */            \
    X(A_C5_CREATE_RC,             10)                                 \
    X(A_C5_GET_VALUE,             11)                                 \
    X(A_C5_GET_RC,                12)                                 \
    /* classes 6, 7: destroy a bad id and id 0 */                      \
    X(A_C6_DESTROY_BAD_ID_RC,     13)                                 \
    X(A_C7_DESTROY_ZERO_ID_RC,    14)                                 \
    /* class 8: destroy an already destroyed flag */                   \
    X(A_C8_CREATE_RC,             15)                                 \
    X(A_C8_DESTROY1_RC,           16)                                 \
    X(A_C8_DESTROY2_RC,           17)                                 \
    /* class 9: AND wait with a zero bit pattern; class 11 */          \
    X(A_C9_WAIT_RC,               18)                                 \
    X(A_C9_RES_WORD,              19)                                 \
    /* class 10: a null result pointer on a wait satisfied at once */  \
    X(A_C10_WAIT_NULL_RES_RC,     20)                                 \
    /* class 11: a wait with every mode bit set */                     \
    X(A_C11_WAIT_BAD_MODE_RC,     21)                                 \
    X(A_C11_RES_WORD,             22)                                 \
    /* class 12: trywait with every mode bit set */                    \
    X(A_C12_TRYWAIT_RC,           23)                                 \
    X(A_C12_RES_WORD,             24)                                 \
    /* class 13: trywait with AND, OR and a clear bit together */      \
    X(A_C13_TRYWAIT_RC,           25)                                 \
    X(A_C13_RES_WORD,             26)                                 \
    /* class 14: an OR trywait with a zero bit pattern */              \
    X(A_C14_TRYWAIT_RC,           27)                                 \
    X(A_C14_RES_WORD,             28)                                 \
    X(A_C14_GET_VALUE,            29)                                 \
    X(A_C14_GET_RC,               30)                                 \
    /* class 15: an OR trywait that matches, clearing its bits */      \
    X(A_C15_CREATE_RC,            31)                                 \
    X(A_C15_TRYWAIT_RC,           32)                                 \
    X(A_C15_RES_WORD,             33)                                 \
    X(A_C15_GET_VALUE,            34)                                 \
    X(A_C15_GET_RC,               35)                                 \
    /* class 16: the same trywait once the bits are gone */            \
    X(A_C16_TRYWAIT_RC,           36)                                 \
    X(A_C16_RES_WORD,             37)                                 \
    /* class 17: a null result pointer on a trywait that matches */    \
    X(A_C17_TRYWAIT_NULL_RES_RC,  38)                                 \
    X(A_C17_GET_VALUE,            39)                                 \
    X(A_C17_GET_RC,               40)                                 \
    /* class 18: set with id 0 */                                     \
    X(A_C18_SET_ZERO_ID_RC,       41)                                 \
    /* class 19: set wide patterns into a value that holds bits */     \
    X(A_C19_CREATE_RC,            42)                                 \
    X(A_C19_SET1_RC,              43)                                 \
    X(A_C19_VALUE1,               44)                                 \
    X(A_C19_GET1_RC,              45)                                 \
    X(A_C19_SET2_RC,              46)                                 \
    X(A_C19_VALUE2,               47)                                 \
    X(A_C19_GET2_RC,              48)                                 \
    X(A_C19_SET3_RC,              49)                                 \
    X(A_C19_VALUE3,               50)                                 \
    X(A_C19_GET3_RC,              51)                                 \
    /* class 20: clear with id 0 and with a bad id */                  \
    X(A_C20_CLEAR_ZERO_ID_RC,     52)                                 \
    X(A_C20_CLEAR_BAD_ID_RC,      53)                                 \
    /* class 21: a wide clear pattern: kept bits or removed bits */    \
    X(A_C21_CREATE_RC,            54)                                 \
    X(A_C21_CLEAR_RC,             55)                                 \
    X(A_C21_VALUE,                56)                                 \
    X(A_C21_GET_RC,               57)                                 \
    /* class 22: a clear pattern of zero on a non-empty value */       \
    X(A_C22_CREATE_RC,            58)                                 \
    X(A_C22_CLEAR_RC,             59)                                 \
    X(A_C22_VALUE,                60)                                 \
    X(A_C22_GET_RC,               61)                                 \
    /* class 23: a clear pattern of all ones on a non-empty value */   \
    X(A_C23_CREATE_RC,            62)                                 \
    X(A_C23_CLEAR_RC,             63)                                 \
    X(A_C23_VALUE,                64)                                 \
    X(A_C23_GET_RC,               65)                                 \
    /* class 24: cancel with id 0 and with a bad id */                 \
    X(A_C24_CANCEL_ZERO_ID_RC,    66)                                 \
    X(A_C24_COUNT_ZERO_ID,        67)                                 \
    X(A_C24_CANCEL_BAD_ID_RC,     68)                                 \
    X(A_C24_COUNT_BAD_ID,         69)                                 \
    /* class 25: cancel a live flag with no waiter */                  \
    X(A_C25_CANCEL_RC,            70)                                 \
    X(A_C25_COUNT,                71)                                 \
    X(A_C25_VALUE,                72)                                 \
    X(A_C25_GET_RC,               73)                                 \
    /* classes 26, 27, 28: get refusals and the value word after */    \
    X(A_C26_GET_NULL_VALUE_RC,    74)                                 \
    X(A_C27_GET_ZERO_ID_RC,       75)                                 \
    X(A_C28_VALUE_WORD,           76)                                 \
    /* the destroy of every flag the probe still holds */              \
    X(A_DESTROY_A_RC,             77)                                 \
    X(A_DESTROY_D_RC,             78)                                 \
    X(A_DESTROY_E_RC,             79)                                 \
    X(A_DESTROY_F_RC,             80)                                 \
    X(A_DESTROY_G_RC,             81)                                 \
    X(A_DESTROY_H_RC,             82)

enum cgef_slot {
#define CGEF_SLOT_ENUM(name, index) name = (index),
    CGEF_SLOT_LIST(CGEF_SLOT_ENUM)
#undef CGEF_SLOT_ENUM
    CGEF_SLOT_COUNT = 83
};

#define CGEF_RESULT_BYTES (CGEF_SLOT_COUNT * CGEF_SLOT_BYTES)

/* The slot sentinel: a payload slot the program never wrote. Just
 * before it writes the frame the program counts the slots that still
 * hold it and records that count in A_SENTINEL_COUNT. */
#define CGEF_SLOT_SENTINEL 0x5C1F5C1F5C1F5C1FULL

/* The output-word sentinels, distinct from CGEF_SLOT_SENTINEL so that
 * "the kernel did not write this output word" and "the program did not
 * fill this slot" never look alike. */
#define CGEF_OUT_SENTINEL64 0xA5A5A5A5A5A5A5A5ULL
#define CGEF_OUT_SENTINEL32 0xA5A5A5A5U

/* A slot whose call the run did not need to make (a cleanup destroy
 * after a create that the kernel refused). */
#define CGEF_SLOT_NOT_NEEDED 0x4E4F544E45454445ULL /* "NOTNEEDE" */

#endif /* CGEF_SLOTS_H */
