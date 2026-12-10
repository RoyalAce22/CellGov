/* Frame layout of rsx_driver_queue_flags: the word index of every slot
 * the PPU program records into.
 *
 * ppu/main.c includes this header and stores only through the macros
 * below; host_check.c in the test directory includes the same header
 * and checks the layout against manifest.toml. Nothing here uses a
 * PSL1GHT type, so the host compiler reads it too.
 *
 * The frame payload is DQ_FRAME_WORDS big-endian u32 words:
 *
 *   0 .. 27      the header, one macro per word (W_* below)
 *   28 .. 51     the snapshot taken before any method
 *   52 .. 2811   552 method records of five words each
 *   2812 .. 3003 the eight class-5 snapshots, one per head
 *   3004 .. 3027 the snapshot taken after the flag words were restored
 *   3028 .. 3579 one poll count per method
 *   3580         the poll count of the final get-reaches-put drain
 */

#ifndef CGOV_RSX_DRIVER_QUEUE_FLAGS_LAYOUT_H
#define CGOV_RSX_DRIVER_QUEUE_FLAGS_LAYOUT_H

/* Shape of the run: eight head slots, and per head the methods of
 * class 1 (every bit index 0..31), class 2 (three arguments above 31),
 * class 3 (one in-range argument into a word holding only the
 * completed-flip bit) and class 4 (every argument 0..31 with no clear
 * between them, then one argument a second time). */
#define DQ_HEADS            8
#define DQ_C1_ARGS          32
#define DQ_C2_ARGS          3
#define DQ_C3_ARGS          1
#define DQ_C4_ARGS          33
#define DQ_METHODS_PER_HEAD (DQ_C1_ARGS + DQ_C2_ARGS + DQ_C3_ARGS + DQ_C4_ARGS)
#define DQ_METHODS          (DQ_HEADS * DQ_METHODS_PER_HEAD)

/* Where each class's methods begin inside one head's run. */
#define DQ_C1_FIRST 0
#define DQ_C2_FIRST (DQ_C1_FIRST + DQ_C1_ARGS)
#define DQ_C3_FIRST (DQ_C2_FIRST + DQ_C2_ARGS)
#define DQ_C4_FIRST (DQ_C3_FIRST + DQ_C3_ARGS)

/* Header. */
#define W_ALLOC_RC        0  /* step 1, sysMemoryAllocate */
#define W_RSXINIT_RC      1  /* step 2, rsxInit */
#define W_LABEL0_ADDR     2  /* gcmGetLabelAddress(0) */
#define W_DRIVER_INFO     3  /* the driver-info address used */
#define W_DI_VERSION      4  /* driver info + 0x00, the driver version */
#define W_DI_CHANNEL      5  /* driver info + 0x0C, the hardware channel */
#define W_SANITY_OK       6  /* 1 when both sanity words matched */
#define W_PAGE_ATTR_RC    7  /* step 4, sys_memory_get_page_attribute */
#define W_PA_ATTR_HI      8  /* its answer, raw: attribute, high word */
#define W_PA_ATTR_LO      9  /*                attribute, low word */
#define W_PA_RIGHT_HI    10  /*                access right, high word */
#define W_PA_RIGHT_LO    11  /*                access right, low word */
#define W_PA_PAGE_SIZE   12  /*                page size */
#define W_PA_PAD         13  /*                the word after page size */
#define W_WRITABLE       14  /* 1 when the block may be stored into */
#define W_SKIPPED        15  /* bit 0 class 1, bit 1 class 2, bit 2 class 3 */
#define W_SKIP_REASON    16  /* 0 none, 1 the call failed, 2 not read-write */
#define W_FIRST_FAIL     17  /* the first step that failed, 0 when none */
#define W_TIMEOUT_STEP   18  /* the step that timed out, 0 when none */
#define W_TIMEOUT_HEAD   19  /* its head slot, 0xffffffff when none */
#define W_TIMEOUT_ARG    20  /* its argument, 0xffffffff when none */
#define W_TIMEOUT_METHOD 21  /* its method index, 0xffffffff when none */
#define W_METHODS_SENT   22  /* how many methods reached the stream */
#define W_HEADS_DONE     23  /* how many heads finished their classes */
#define W_RESTORED       24  /* 1 when the flag words were stored back */
#define W_DRAIN_OK       25  /* 1 when get reached put at the end */
#define W_PA_ADDR        26  /* the address the page-attribute call took */
#define W_REF_FIRST      27  /* the reference value of method 0; method m
                              * used W_REF_FIRST + m */
#define DQ_HEADER_WORDS  28

/* A snapshot: per head slot, the word just below its flag word, the
 * flag word, and the word just above it. */
#define DQ_SNAP_WORDS        (3 * DQ_HEADS)
#define W_SNAP_BELOW(base, h) ((base) + 3 * (h) + 0)
#define W_SNAP_FLAG(base, h)  ((base) + 3 * (h) + 1)
#define W_SNAP_ABOVE(base, h) ((base) + 3 * (h) + 2)

/* The snapshot taken before any method. */
#define W_START_SNAP DQ_HEADER_WORDS

/* One method record. m is DQ_METHOD(head, k), k counting the head's own
 * methods from DQ_C1_FIRST. */
#define W_METHODS        (W_START_SNAP + DQ_SNAP_WORDS)
#define DQ_METHOD_WORDS  5
#define DQ_METHOD(h, k)  ((h) * DQ_METHODS_PER_HEAD + (k))
#define W_METHOD(m)      (W_METHODS + DQ_METHOD_WORDS * (m))
#define W_M_HEAD(m)      (W_METHOD(m) + 0)  /* the head slot */
#define W_M_ARG(m)       (W_METHOD(m) + 1)  /* the argument word sent */
#define W_M_BEFORE(m)    (W_METHOD(m) + 2)  /* the flag word before it */
#define W_M_REF(m)       (W_METHOD(m) + 3)  /* once the reference landed */
#define W_M_SLEEP(m)     (W_METHOD(m) + 4)  /* after the sleep */

/* Class 5: one snapshot after each head's methods. */
#define W_CLASS5         (W_METHODS + DQ_METHOD_WORDS * DQ_METHODS)
#define W_CLASS5_SNAP(h) (W_CLASS5 + DQ_SNAP_WORDS * (h))

/* The snapshot taken after the flag words were restored. */
#define W_END_SNAP (W_CLASS5 + DQ_SNAP_WORDS * DQ_HEADS)

/* The poll counts, one contiguous block: one per method, then the
 * drain's. These are the frame's only volatile words. */
#define W_POLLS       (W_END_SNAP + DQ_SNAP_WORDS)
#define W_M_POLLS(m)  (W_POLLS + (m))
#define W_DRAIN_POLLS (W_POLLS + DQ_METHODS)
#define DQ_POLL_SLOTS (DQ_METHODS + 1)

#define DQ_FRAME_WORDS (W_POLLS + DQ_POLL_SLOTS)
#define DQ_FRAME_BYTES (4 * DQ_FRAME_WORDS)

#endif /* CGOV_RSX_DRIVER_QUEUE_FLAGS_LAYOUT_H */
