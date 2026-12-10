/* Result-frame slot layout of lv2_semaphore_refusals_wakes.
 *
 * Every result of the test has exactly one 4-byte slot in the payload.
 * The PPU program (ppu/main.c) places its results through the R_*
 * word indices below, and the host frame-slot self-check
 * (../host_check.c) expands SEMW_SLOT_TABLE to prove that the slots
 * tile the payload: each one inside it, no two overlapping, every byte
 * covered, and the payload the size of the manifest's result region.
 *
 * Indices chain from the group before them, so a group that changes
 * length moves the groups after it and the self-check still holds.
 *
 * Slot values:
 *   SEMW_SENTINEL    the preset of every slot before the run; a slot
 *                    that still holds it at frame time was never
 *                    written, and SEMW_PENDING/SEMW_NOT_CALLED exist so
 *                    that no written slot can carry this value
 *   SEMW_NOT_CALLED  a call this run deliberately did not make (the
 *                    destroy of a create that was refused, a release
 *                    post for a waiter that had already returned)
 *   SEMW_PENDING     a waiter's wait answer read while that waiter was
 *                    still parked
 *   SEMW_PRESET      the preset of a kernel output word (the create's
 *                    id output, the get_value output); a slot holding
 *                    it means the kernel left the word alone
 */

#ifndef SEMW_LAYOUT_H
#define SEMW_LAYOUT_H

#define SEMW_SENTINEL    0x5C1F5C1Fu
#define SEMW_PRESET      0xA5A5A5A5u
#define SEMW_NOT_CALLED  0x4E4F5443u
#define SEMW_PENDING     0x50454E44u

/* ---- header: four words ------------------------------------------ */
#define R_FAILED_STEP      0
#define R_FAILED_RC        1
#define R_SENTINEL_COUNT   2
#define R_NSLOTS           3
#define R_HDR_WORDS        4

/* The sentinel count of R_SENTINEL_COUNT covers the data slots only;
 * the four header words are written as the frame goes out. */
#define SEMW_FIRST_DATA_SLOT R_HDR_WORDS

/* ---- classes 1 to 5: the count-range refusals of create ---------- */
/* Three words per class: the create's answer, whether the id output
 * word changed from SEMW_PRESET, and the answer of the destroy that
 * follows a create that succeeded. */
#define R_CREATE_BASE       R_HDR_WORDS
#define R_CREATE_CASES      5
#define R_CREATE_STRIDE     3
#define R_CREATE_RC         0
#define R_CREATE_ID_WRITTEN 1
#define R_CREATE_DESTROY_RC 2
#define R_CREATE_SLOT(k, f) (R_CREATE_BASE + (k) * R_CREATE_STRIDE + (f))
#define R_CREATE_WORDS      (R_CREATE_CASES * R_CREATE_STRIDE)

/* ---- the semaphore behind the stale id (setup) ------------------- */
#define R_STALE_SETUP_BASE  (R_CREATE_BASE + R_CREATE_WORDS)
#define R_STALE_CREATE_RC   (R_STALE_SETUP_BASE + 0)
#define R_STALE_DESTROY_RC  (R_STALE_SETUP_BASE + 1)
#define R_STALE_SETUP_WORDS 2

/* ---- classes 6 to 11: ids that name no live semaphore ------------ */
/* One nine-word block per dead id, in call order. */
#define R_DEAD_POST1    0
#define R_DEAD_POST0    1
#define R_DEAD_POSTNEG  2
#define R_DEAD_WAIT_T   3
#define R_DEAD_WAIT_U   4
#define R_DEAD_GV_RC    5
#define R_DEAD_GV_VAL   6
#define R_DEAD_TRYWAIT  7
#define R_DEAD_DESTROY  8
#define R_DEAD_WORDS    9

#define R_ZERO_BASE   (R_STALE_SETUP_BASE + R_STALE_SETUP_WORDS)
#define R_STALE_BASE  (R_ZERO_BASE + R_DEAD_WORDS)

/* ---- classes 12 and 13: count bookkeeping with nobody parked ----- */
#define R_CNT_BASE       (R_STALE_BASE + R_DEAD_WORDS)
#define R_CNT_CREATE_RC  (R_CNT_BASE + 0)
#define R_CNT_GV0_RC     (R_CNT_BASE + 1)
#define R_CNT_GV0_VAL    (R_CNT_BASE + 2)
#define R_CNT_WAIT_RC    (R_CNT_BASE + 3)
#define R_CNT_GV1_RC     (R_CNT_BASE + 4)
#define R_CNT_GV1_VAL    (R_CNT_BASE + 5)
#define R_CNT_TRYWAIT_RC (R_CNT_BASE + 6)
#define R_CNT_GV2_RC     (R_CNT_BASE + 7)
#define R_CNT_GV2_VAL    (R_CNT_BASE + 8)
#define R_CNT_DESTROY_RC (R_CNT_BASE + 9)
#define R_CNT_WORDS      10

/* ---- classes 14 and 15: three waiters on one semaphore ----------- */
#define R_A_BASE          (R_CNT_BASE + R_CNT_WORDS)
#define R_A_CREATE_RC     (R_A_BASE + 0)
#define R_A_TCREATE_RC(i) (R_A_BASE + 1 + (i))
#define R_A_OWN_FLAG(i)   (R_A_BASE + 4 + (i))
#define R_A_OWN_WAIT(i)   (R_A_BASE + 7 + (i))
/* class 14: the post of 1 */
#define R_A14_PRE_FLAG(i) (R_A_BASE + 10 + (i))
#define R_A14_POST_RC     (R_A_BASE + 13)
#define R_A14_FLAG(i)     (R_A_BASE + 14 + (i))
#define R_A14_WAIT(i)     (R_A_BASE + 17 + (i))
#define R_A14_GV_RC       (R_A_BASE + 20)
#define R_A14_GV_VAL      (R_A_BASE + 21)
/* class 15: the post of 2 */
#define R_A15_PRE_FLAG(i) (R_A_BASE + 22 + (i))
#define R_A15_POST_RC     (R_A_BASE + 25)
#define R_A15_FLAG(i)     (R_A_BASE + 26 + (i))
#define R_A15_WAIT(i)     (R_A_BASE + 29 + (i))
#define R_A15_GV_RC       (R_A_BASE + 32)
#define R_A15_GV_VAL      (R_A_BASE + 33)
#define R_A_RELEASE_RC(i) (R_A_BASE + 34 + (i))
#define R_A_JOIN_RC(i)    (R_A_BASE + 37 + (i))
#define R_A_DESTROY_RC    (R_A_BASE + 40)
#define R_A_WORDS         41

/* ---- class 16: one waiter, post of 2 under a maximum of 2 -------- */
#define R_B_BASE         (R_A_BASE + R_A_WORDS)
#define R_B_CREATE_RC    (R_B_BASE + 0)
#define R_B_TCREATE_RC   (R_B_BASE + 1)
#define R_B_OWN_FLAG     (R_B_BASE + 2)
#define R_B_OWN_WAIT     (R_B_BASE + 3)
#define R_B_PRE_FLAG     (R_B_BASE + 4)
#define R_B_POST_RC      (R_B_BASE + 5)
#define R_B_FLAG         (R_B_BASE + 6)
#define R_B_WAIT         (R_B_BASE + 7)
#define R_B_GV_RC        (R_B_BASE + 8)
#define R_B_GV_VAL       (R_B_BASE + 9)
#define R_B_RELEASE_RC   (R_B_BASE + 10)
#define R_B_JOIN_RC      (R_B_BASE + 11)
#define R_B_DESTROY_RC   (R_B_BASE + 12)
#define R_B_WORDS        13

/* ---- class 17: one waiter, post past the maximum and past the
 *      waiters plus the room below it -------------------------------- */
#define R_C_BASE            (R_B_BASE + R_B_WORDS)
#define R_C_CREATE_RC       (R_C_BASE + 0)
#define R_C_TCREATE_RC      (R_C_BASE + 1)
#define R_C_OWN_FLAG        (R_C_BASE + 2)
#define R_C_OWN_WAIT        (R_C_BASE + 3)
#define R_C_PRE_FLAG        (R_C_BASE + 4)
#define R_C_POST_RC         (R_C_BASE + 5)
#define R_C_FLAG            (R_C_BASE + 6)
#define R_C_WAIT            (R_C_BASE + 7)
#define R_C_GV_RC           (R_C_BASE + 8)
#define R_C_GV_VAL          (R_C_BASE + 9)
#define R_C_RELEASE_RC      (R_C_BASE + 10)
#define R_C_RELEASE_FLAG    (R_C_BASE + 11)
#define R_C_RELEASE_WAIT    (R_C_BASE + 12)
#define R_C_RELEASE_GV_RC   (R_C_BASE + 13)
#define R_C_RELEASE_GV_VAL  (R_C_BASE + 14)
#define R_C_JOIN_RC         (R_C_BASE + 15)
#define R_C_DESTROY_RC      (R_C_BASE + 16)
#define R_C_WORDS           17

/* ---- class 18: two waiters on a maximum of 1, a post of 2 -------- */
#define R_D_BASE             (R_C_BASE + R_C_WORDS)
#define R_D_CREATE_RC        (R_D_BASE + 0)
#define R_D_TCREATE_RC(i)    (R_D_BASE + 1 + (i))
#define R_D_OWN_FLAG(i)      (R_D_BASE + 3 + (i))
#define R_D_OWN_WAIT(i)      (R_D_BASE + 5 + (i))
#define R_D_PRE_FLAG(i)      (R_D_BASE + 7 + (i))
#define R_D_POST_RC          (R_D_BASE + 9)
#define R_D_FLAG(i)          (R_D_BASE + 10 + (i))
#define R_D_WAIT(i)          (R_D_BASE + 12 + (i))
#define R_D_GV_RC            (R_D_BASE + 14)
#define R_D_GV_VAL           (R_D_BASE + 15)
/* the two release steps, one per waiter that is still parked */
#define R_D_RA_POST_RC       (R_D_BASE + 16)
#define R_D_RA_FLAG(i)       (R_D_BASE + 17 + (i))
#define R_D_RA_WAIT(i)       (R_D_BASE + 19 + (i))
#define R_D_RA_GV_RC         (R_D_BASE + 21)
#define R_D_RA_GV_VAL        (R_D_BASE + 22)
#define R_D_RB_POST_RC       (R_D_BASE + 23)
#define R_D_RB_FLAG(i)       (R_D_BASE + 24 + (i))
#define R_D_RB_WAIT(i)       (R_D_BASE + 26 + (i))
#define R_D_RB_GV_RC         (R_D_BASE + 28)
#define R_D_RB_GV_VAL        (R_D_BASE + 29)
#define R_D_JOIN_RC(i)       (R_D_BASE + 30 + (i))
#define R_D_DESTROY_RC       (R_D_BASE + 32)
#define R_D_WORDS            33

/* ---- tail: the safety posts a healthy run never needs ------------ */
#define R_EXTRA_POSTS  (R_D_BASE + R_D_WORDS)

#define SEMW_RESULT_WORDS (R_EXTRA_POSTS + 1)
#define SEMW_RESULT_BYTES (SEMW_RESULT_WORDS * 4u)

/* Every slot, once, with the name the self-check and the manifest
 * comment use. S(name, word index). */
#define SEMW_SLOT_TABLE(S)                                              \
    S("failed_step",            R_FAILED_STEP)                          \
    S("failed_rc",              R_FAILED_RC)                            \
    S("sentinel_count",         R_SENTINEL_COUNT)                       \
    S("nslots",                 R_NSLOTS)                               \
                                                                        \
    S("c1_create_rc",           R_CREATE_SLOT(0, R_CREATE_RC))          \
    S("c1_id_written",          R_CREATE_SLOT(0, R_CREATE_ID_WRITTEN))  \
    S("c1_destroy_rc",          R_CREATE_SLOT(0, R_CREATE_DESTROY_RC))  \
    S("c2_create_rc",           R_CREATE_SLOT(1, R_CREATE_RC))          \
    S("c2_id_written",          R_CREATE_SLOT(1, R_CREATE_ID_WRITTEN))  \
    S("c2_destroy_rc",          R_CREATE_SLOT(1, R_CREATE_DESTROY_RC))  \
    S("c3_create_rc",           R_CREATE_SLOT(2, R_CREATE_RC))          \
    S("c3_id_written",          R_CREATE_SLOT(2, R_CREATE_ID_WRITTEN))  \
    S("c3_destroy_rc",          R_CREATE_SLOT(2, R_CREATE_DESTROY_RC))  \
    S("c4_create_rc",           R_CREATE_SLOT(3, R_CREATE_RC))          \
    S("c4_id_written",          R_CREATE_SLOT(3, R_CREATE_ID_WRITTEN))  \
    S("c4_destroy_rc",          R_CREATE_SLOT(3, R_CREATE_DESTROY_RC))  \
    S("c5_create_rc",           R_CREATE_SLOT(4, R_CREATE_RC))          \
    S("c5_id_written",          R_CREATE_SLOT(4, R_CREATE_ID_WRITTEN))  \
    S("c5_destroy_rc",          R_CREATE_SLOT(4, R_CREATE_DESTROY_RC))  \
                                                                        \
    S("stale_setup_create_rc",  R_STALE_CREATE_RC)                      \
    S("stale_setup_destroy_rc", R_STALE_DESTROY_RC)                     \
                                                                        \
    S("zero_post1_rc",          R_ZERO_BASE + R_DEAD_POST1)             \
    S("zero_post0_rc",          R_ZERO_BASE + R_DEAD_POST0)             \
    S("zero_postneg_rc",        R_ZERO_BASE + R_DEAD_POSTNEG)           \
    S("zero_wait_timed_rc",     R_ZERO_BASE + R_DEAD_WAIT_T)            \
    S("zero_wait_untimed_rc",   R_ZERO_BASE + R_DEAD_WAIT_U)            \
    S("zero_get_value_rc",      R_ZERO_BASE + R_DEAD_GV_RC)             \
    S("zero_get_value_word",    R_ZERO_BASE + R_DEAD_GV_VAL)            \
    S("zero_trywait_rc",        R_ZERO_BASE + R_DEAD_TRYWAIT)           \
    S("zero_destroy_rc",        R_ZERO_BASE + R_DEAD_DESTROY)           \
                                                                        \
    S("stale_post1_rc",         R_STALE_BASE + R_DEAD_POST1)            \
    S("stale_post0_rc",         R_STALE_BASE + R_DEAD_POST0)            \
    S("stale_postneg_rc",       R_STALE_BASE + R_DEAD_POSTNEG)          \
    S("stale_wait_timed_rc",    R_STALE_BASE + R_DEAD_WAIT_T)           \
    S("stale_wait_untimed_rc",  R_STALE_BASE + R_DEAD_WAIT_U)           \
    S("stale_get_value_rc",     R_STALE_BASE + R_DEAD_GV_RC)            \
    S("stale_get_value_word",   R_STALE_BASE + R_DEAD_GV_VAL)           \
    S("stale_trywait_rc",       R_STALE_BASE + R_DEAD_TRYWAIT)          \
    S("stale_destroy2_rc",      R_STALE_BASE + R_DEAD_DESTROY)          \
                                                                        \
    S("cnt_create_rc",          R_CNT_CREATE_RC)                        \
    S("cnt_get_value0_rc",      R_CNT_GV0_RC)                           \
    S("cnt_get_value0_word",    R_CNT_GV0_VAL)                          \
    S("cnt_wait_rc",            R_CNT_WAIT_RC)                          \
    S("cnt_get_value1_rc",      R_CNT_GV1_RC)                           \
    S("cnt_get_value1_word",    R_CNT_GV1_VAL)                          \
    S("cnt_trywait_rc",         R_CNT_TRYWAIT_RC)                       \
    S("cnt_get_value2_rc",      R_CNT_GV2_RC)                           \
    S("cnt_get_value2_word",    R_CNT_GV2_VAL)                          \
    S("cnt_destroy_rc",         R_CNT_DESTROY_RC)                       \
                                                                        \
    S("a_create_rc",            R_A_CREATE_RC)                          \
    S("a_tcreate0_rc",          R_A_TCREATE_RC(0))                      \
    S("a_tcreate1_rc",          R_A_TCREATE_RC(1))                      \
    S("a_tcreate2_rc",          R_A_TCREATE_RC(2))                      \
    S("a_own0_flag",            R_A_OWN_FLAG(0))                        \
    S("a_own1_flag",            R_A_OWN_FLAG(1))                        \
    S("a_own2_flag",            R_A_OWN_FLAG(2))                        \
    S("a_own0_wait_rc",         R_A_OWN_WAIT(0))                        \
    S("a_own1_wait_rc",         R_A_OWN_WAIT(1))                        \
    S("a_own2_wait_rc",         R_A_OWN_WAIT(2))                        \
    S("c14_pre0_flag",          R_A14_PRE_FLAG(0))                      \
    S("c14_pre1_flag",          R_A14_PRE_FLAG(1))                      \
    S("c14_pre2_flag",          R_A14_PRE_FLAG(2))                      \
    S("c14_post_rc",            R_A14_POST_RC)                          \
    S("c14_flag0",              R_A14_FLAG(0))                          \
    S("c14_flag1",              R_A14_FLAG(1))                          \
    S("c14_flag2",              R_A14_FLAG(2))                          \
    S("c14_wait0_rc",           R_A14_WAIT(0))                          \
    S("c14_wait1_rc",           R_A14_WAIT(1))                          \
    S("c14_wait2_rc",           R_A14_WAIT(2))                          \
    S("c14_get_value_rc",       R_A14_GV_RC)                            \
    S("c14_get_value_word",     R_A14_GV_VAL)                           \
    S("c15_pre0_flag",          R_A15_PRE_FLAG(0))                      \
    S("c15_pre1_flag",          R_A15_PRE_FLAG(1))                      \
    S("c15_pre2_flag",          R_A15_PRE_FLAG(2))                      \
    S("c15_post_rc",            R_A15_POST_RC)                          \
    S("c15_flag0",              R_A15_FLAG(0))                          \
    S("c15_flag1",              R_A15_FLAG(1))                          \
    S("c15_flag2",              R_A15_FLAG(2))                          \
    S("c15_wait0_rc",           R_A15_WAIT(0))                          \
    S("c15_wait1_rc",           R_A15_WAIT(1))                          \
    S("c15_wait2_rc",           R_A15_WAIT(2))                          \
    S("c15_get_value_rc",       R_A15_GV_RC)                            \
    S("c15_get_value_word",     R_A15_GV_VAL)                           \
    S("a_release0_post_rc",     R_A_RELEASE_RC(0))                      \
    S("a_release1_post_rc",     R_A_RELEASE_RC(1))                      \
    S("a_release2_post_rc",     R_A_RELEASE_RC(2))                      \
    S("a_join0_rc",             R_A_JOIN_RC(0))                         \
    S("a_join1_rc",             R_A_JOIN_RC(1))                         \
    S("a_join2_rc",             R_A_JOIN_RC(2))                         \
    S("a_destroy_rc",           R_A_DESTROY_RC)                         \
                                                                        \
    S("c16_create_rc",          R_B_CREATE_RC)                          \
    S("c16_tcreate_rc",         R_B_TCREATE_RC)                         \
    S("c16_own_flag",           R_B_OWN_FLAG)                           \
    S("c16_own_wait_rc",        R_B_OWN_WAIT)                           \
    S("c16_pre_flag",           R_B_PRE_FLAG)                           \
    S("c16_post_rc",            R_B_POST_RC)                            \
    S("c16_flag",               R_B_FLAG)                               \
    S("c16_wait_rc",            R_B_WAIT)                               \
    S("c16_get_value_rc",       R_B_GV_RC)                              \
    S("c16_get_value_word",     R_B_GV_VAL)                             \
    S("c16_release_post_rc",    R_B_RELEASE_RC)                         \
    S("c16_join_rc",            R_B_JOIN_RC)                            \
    S("c16_destroy_rc",         R_B_DESTROY_RC)                         \
                                                                        \
    S("c17_create_rc",          R_C_CREATE_RC)                          \
    S("c17_tcreate_rc",         R_C_TCREATE_RC)                         \
    S("c17_own_flag",           R_C_OWN_FLAG)                           \
    S("c17_own_wait_rc",        R_C_OWN_WAIT)                           \
    S("c17_pre_flag",           R_C_PRE_FLAG)                           \
    S("c17_post_rc",            R_C_POST_RC)                            \
    S("c17_flag",               R_C_FLAG)                               \
    S("c17_wait_rc",            R_C_WAIT)                               \
    S("c17_get_value_rc",       R_C_GV_RC)                              \
    S("c17_get_value_word",     R_C_GV_VAL)                             \
    S("c17_release_post_rc",    R_C_RELEASE_RC)                         \
    S("c17_release_flag",       R_C_RELEASE_FLAG)                       \
    S("c17_release_wait_rc",    R_C_RELEASE_WAIT)                       \
    S("c17_release_gv_rc",      R_C_RELEASE_GV_RC)                      \
    S("c17_release_gv_word",    R_C_RELEASE_GV_VAL)                     \
    S("c17_join_rc",            R_C_JOIN_RC)                            \
    S("c17_destroy_rc",         R_C_DESTROY_RC)                         \
                                                                        \
    S("c18_create_rc",          R_D_CREATE_RC)                          \
    S("c18_tcreate0_rc",        R_D_TCREATE_RC(0))                      \
    S("c18_tcreate1_rc",        R_D_TCREATE_RC(1))                      \
    S("c18_own0_flag",          R_D_OWN_FLAG(0))                        \
    S("c18_own1_flag",          R_D_OWN_FLAG(1))                        \
    S("c18_own0_wait_rc",       R_D_OWN_WAIT(0))                        \
    S("c18_own1_wait_rc",       R_D_OWN_WAIT(1))                        \
    S("c18_pre0_flag",          R_D_PRE_FLAG(0))                        \
    S("c18_pre1_flag",          R_D_PRE_FLAG(1))                        \
    S("c18_post_rc",            R_D_POST_RC)                            \
    S("c18_flag0",              R_D_FLAG(0))                            \
    S("c18_flag1",              R_D_FLAG(1))                            \
    S("c18_wait0_rc",           R_D_WAIT(0))                            \
    S("c18_wait1_rc",           R_D_WAIT(1))                            \
    S("c18_get_value_rc",       R_D_GV_RC)                              \
    S("c18_get_value_word",     R_D_GV_VAL)                             \
    S("c18_releaseA_post_rc",   R_D_RA_POST_RC)                         \
    S("c18_releaseA_flag0",     R_D_RA_FLAG(0))                         \
    S("c18_releaseA_flag1",     R_D_RA_FLAG(1))                         \
    S("c18_releaseA_wait0_rc",  R_D_RA_WAIT(0))                         \
    S("c18_releaseA_wait1_rc",  R_D_RA_WAIT(1))                         \
    S("c18_releaseA_gv_rc",     R_D_RA_GV_RC)                           \
    S("c18_releaseA_gv_word",   R_D_RA_GV_VAL)                          \
    S("c18_releaseB_post_rc",   R_D_RB_POST_RC)                         \
    S("c18_releaseB_flag0",     R_D_RB_FLAG(0))                         \
    S("c18_releaseB_flag1",     R_D_RB_FLAG(1))                         \
    S("c18_releaseB_wait0_rc",  R_D_RB_WAIT(0))                         \
    S("c18_releaseB_wait1_rc",  R_D_RB_WAIT(1))                         \
    S("c18_releaseB_gv_rc",     R_D_RB_GV_RC)                           \
    S("c18_releaseB_gv_word",   R_D_RB_GV_VAL)                          \
    S("c18_join0_rc",           R_D_JOIN_RC(0))                         \
    S("c18_join1_rc",           R_D_JOIN_RC(1))                         \
    S("c18_destroy_rc",         R_D_DESTROY_RC)                         \
                                                                        \
    S("extra_release_posts",    R_EXTRA_POSTS)

#endif /* SEMW_LAYOUT_H */
