/* Frame slot indices for rsx_channel_semaphore_methods.
 *
 * The result frame is CGOV_WORDS big-endian u32 words. Every word the
 * PPU program records into has a slot index here, and nothing else
 * writes the frame. ppu/main.c includes this header, and so does
 * host_check.c in the test directory, which checks on the host that the
 * indices are distinct, inside the frame, gapless, that the frame size
 * matches manifest.toml's result region, and that the poll-count slots
 * are exactly the manifest's volatile list.
 *
 * Four slot families:
 *   CGOV_FIXED_SLOTS(X)  the scalar slots, w0 - w7 and w21 - w52
 *   W_LABEL_DIST(i)      w8 + i, i < CGOV_LABELS (class 17)
 *   W_STEP_SEEN/WORD/POLLS(k)
 *                        w53 + 3k, k < CGOV_STEPS (the per-step record)
 *   W_SNAP(s, i)         w86 + 13s + i, s < CGOV_SNAPS (the label
 *                        snapshot after step s + 3)
 */

#ifndef CGOV_SLOTS_H
#define CGOV_SLOTS_H

/* The labels the test uses, in snapshot order. */
#define CGOV_LABELS 13

/* Command steps, 1-based in the frame: 1 class 1, 2 class 2,
 * 3 class 3, 4 class 5, 5 class 6, 6 class 7, 7 class 8, 8 class 9,
 * 9 class 10, 10 class 11, 11 class 4. */
#define CGOV_STEPS 11

/* Label snapshots, one after each of steps 3 to 11. */
#define CGOV_SNAPS 9

#define W_RSXINIT_RC        0  /* rsxInit return code */
#define W_ALLOC_RC          1  /* sysMemoryAllocate return code */
#define W_FIRST_FAIL        2  /* first step whose poll timed out, 0 = none */
#define W_LAST_STEP         3  /* last step the program reached */
#define W_LABEL0_HI         4  /* gcmGetLabelAddress(0), high 32 bits */
#define W_LABEL0_LO         5  /* gcmGetLabelAddress(0), low 32 bits */
#define W_CTRL_HI           6  /* gcmGetControlRegister(), high 32 bits */
#define W_CTRL_LO           7  /* gcmGetControlRegister(), low 32 bits */

/* class 17: each label's address minus label 0's address. */
#define W_LABEL_DIST_BASE   8
#define W_LABEL_DIST(i)     (W_LABEL_DIST_BASE + (i))

/* class 16: the control register once the stream has drained after
 * step 9, against the IO offset of the end of the commands so far. */
#define W_C16_SEEN         21  /* 0 = get met put, 1 = timed out */
#define W_C16_POLLS        22  /* poll count */
#define W_C16_PUT          23
#define W_C16_GET          24
#define W_C16_REF          25
#define W_C16_IOOFF        26  /* rsxAddressToOffset(context->current) */

/* class 11 extras (step 10). */
#define W_C11_ACQ_READBACK 27  /* the acquired label read back before the flush */
#define W_C11_ACQ_HDR_OFF  28  /* IO offset of the acquire's method header */
#define W_C11_AFTER_ARG_OFF 29 /* IO offset of the word after its argument */
#define W_C11_REF_SEEN     30  /* the set reference queued behind the acquire */
#define W_C11_REF_WORD     31
#define W_C11_REF_POLLS    32  /* poll count */
#define W_C11_DRAIN_SEEN   33  /* get met put after the sequence */
#define W_C11_DRAIN_POLLS  34  /* poll count */
#define W_C11_GET          35
#define W_C11_PUT          36

/* class 4 extras (step 11). */
#define W_C4_GET_BEFORE    37
#define W_C4_PUT_BEFORE    38
#define W_C4_REF_SEEN      39  /* the fresh set reference after the select */
#define W_C4_REF_WORD      40
#define W_C4_REF_POLLS     41  /* poll count */
#define W_C4_GET_AFTER     42
#define W_C4_PUT_AFTER     43

/* The final drain and the safety cleanup. */
#define W_FINAL_DRAIN_SEEN  44 /* 0 = get met put, 1 = timed out */
#define W_FINAL_DRAIN_POLLS 45 /* poll count */
#define W_FINAL_GET         46
#define W_FINAL_PUT         47
#define W_CLEANUP_RAN       48 /* 1 = the awaited value was written again */
#define W_CLEANUP_SEEN      49 /* 0 = get met put after the cleanup */
#define W_CLEANUP_POLLS     50 /* poll count */
#define W_CLEANUP_GET       51
#define W_CLEANUP_PUT       52

#define CGOV_FIXED_SLOTS(X) \
    X(W_RSXINIT_RC)         \
    X(W_ALLOC_RC)           \
    X(W_FIRST_FAIL)         \
    X(W_LAST_STEP)          \
    X(W_LABEL0_HI)          \
    X(W_LABEL0_LO)          \
    X(W_CTRL_HI)            \
    X(W_CTRL_LO)            \
    X(W_C16_SEEN)           \
    X(W_C16_POLLS)          \
    X(W_C16_PUT)            \
    X(W_C16_GET)            \
    X(W_C16_REF)            \
    X(W_C16_IOOFF)          \
    X(W_C11_ACQ_READBACK)   \
    X(W_C11_ACQ_HDR_OFF)    \
    X(W_C11_AFTER_ARG_OFF)  \
    X(W_C11_REF_SEEN)       \
    X(W_C11_REF_WORD)       \
    X(W_C11_REF_POLLS)      \
    X(W_C11_DRAIN_SEEN)     \
    X(W_C11_DRAIN_POLLS)    \
    X(W_C11_GET)            \
    X(W_C11_PUT)            \
    X(W_C4_GET_BEFORE)      \
    X(W_C4_PUT_BEFORE)      \
    X(W_C4_REF_SEEN)        \
    X(W_C4_REF_WORD)        \
    X(W_C4_REF_POLLS)       \
    X(W_C4_GET_AFTER)       \
    X(W_C4_PUT_AFTER)       \
    X(W_FINAL_DRAIN_SEEN)   \
    X(W_FINAL_DRAIN_POLLS)  \
    X(W_FINAL_GET)          \
    X(W_FINAL_PUT)          \
    X(W_CLEANUP_RAN)        \
    X(W_CLEANUP_SEEN)       \
    X(W_CLEANUP_POLLS)      \
    X(W_CLEANUP_GET)        \
    X(W_CLEANUP_PUT)

/* The per-step record: seen or timed out, the polled word as read, the
 * poll count. */
#define W_STEP_BASE        53
#define W_STEP_SEEN(k)     (W_STEP_BASE + 3 * (k))
#define W_STEP_WORD(k)     (W_STEP_BASE + 3 * (k) + 1)
#define W_STEP_POLLS(k)    (W_STEP_BASE + 3 * (k) + 2)

/* The label snapshot after step s + 3: every label the test uses. */
#define W_SNAP_BASE        86
#define W_SNAP(s, i)       (W_SNAP_BASE + CGOV_LABELS * (s) + (i))

#define CGOV_WORDS         203

/* The poll-count slots that are not in a step record; the step records
 * add W_STEP_POLLS(k) for every k. Together they are the manifest's
 * volatile list. */
#define CGOV_FIXED_POLL_SLOTS(X) \
    X(W_C16_POLLS)               \
    X(W_C11_REF_POLLS)           \
    X(W_C11_DRAIN_POLLS)         \
    X(W_C4_REF_POLLS)            \
    X(W_FINAL_DRAIN_POLLS)       \
    X(W_CLEANUP_POLLS)

#endif /* CGOV_SLOTS_H */
