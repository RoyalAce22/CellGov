/* PPU program: brings up an RSX context through libgcm, then writes the
 * channel object's (class 0x406E) reference and semaphore methods by
 * hand into libgcm's command buffer and reads back, through the
 * pointers libgcm returns, what each one did:
 *
 *   SET_REF (0x50)                  the control register's reference word
 *   SET_CTX_DMA_SEMAPHORE (0x60)    which semaphore DMA object is selected
 *   SEMAPHORE_OFFSET (0x64)         which label a release lands in
 *   SEMAPHORE_ACQUIRE (0x68)        a wait for a value the label holds
 *   SEMAPHORE_RELEASE (0x6C)        the value a release writes
 *
 * A method header is count << 18 | method. A semaphore offset is the
 * label index times the label stride, 0x10. Every label is a user label
 * (index 69 and up); the PPU fills each with a marker of its own before
 * the step that writes it, so a stray or a missing write is visible.
 *
 * The test queues no acquire of a value its label does not hold: a
 * stalled acquire is a suspected console crasher. Step 10's acquire
 * waits for the value the PPU has just written into the label, and the
 * program reads that label back before it flushes.
 *
 * Steps, in the order they run (the frame numbers them 1 to 11):
 *    1  class 1   SET_REF of 0x12345678, after the PPU cleared the word
 *    2  class 2   SET_REF of 0x87654321, the top bit set
 *    3  class 3   select the read-only semaphore object 0x66616661,
 *                 then SET_REF of 0xc0de0003
 *    4  class 5   offset L_A, release; offset L_B, release
 *    5  class 6   offset L_PERSIST, release, release with no offset
 *    6  class 7   release of 0
 *    7  class 8   release of 1
 *    8  class 9   release of 0xffffffff
 *    9  class 10  release of 0x1a2b3c4d
 *       class 16  drain, then the control register and the IO offset of
 *                 the end of the commands so far
 *   10  class 11  offset L_ACQ, acquire the value it holds, offset
 *                 L_REL, release, SET_REF of 0xc0de0011
 *   11  class 4   select the read-write semaphore object 0x66606660,
 *                 offset L_RW, release, SET_REF of 0xc0de0004
 *
 * Then the final drain, and the safety cleanup if step 10 or the drain
 * timed out: the awaited value goes into the acquired label again and
 * the program polls for put and get to meet, so the process never exits
 * with the channel parked on an acquire.
 *
 * ppu/slots.h holds the frame's word indices and the manifest's layout
 * comment lists them.
 */

#include <sys/memory.h>
#include <sys/process.h>
#include <sys/tty.h>
#include <rsx/gcm_sys.h>
#include <rsx/nv40.h>
#include <rsx/rsx.h>

#include "cgov_out.h"
#include "slots.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define HOST_SIZE (1024 * 1024)
#define CMD_SIZE  0x10000
#define MAX_POLLS 10000u

#define COUNT_SHIFT  18
#define LABEL_STRIDE 0x10

/* The semaphore DMA object handles, as RPCS3's gcm_enums.h names them:
 * CELL_GCM_CONTEXT_DMA_SEMAPHORE_R and CELL_GCM_CONTEXT_DMA_SEMAPHORE_RW. */
#define DMA_SEMAPHORE_R  0x66616661u
#define DMA_SEMAPHORE_RW 0x66606660u

/* The labels, in snapshot order. */
#define LI_BELOW   0   /* class 5: just below the lower of the pair */
#define LI_A       1   /* class 5: the lower */
#define LI_MID     2   /* class 5: between the pair */
#define LI_B       3   /* class 5: the higher */
#define LI_ABOVE   4   /* class 5: just above the higher */
#define LI_PERSIST 5   /* class 6 */
#define LI_ZERO    6   /* class 7 */
#define LI_ONE     7   /* class 8 */
#define LI_ONES    8   /* class 9 */
#define LI_BYTES   9   /* class 10 */
#define LI_ACQ    10   /* class 11: the acquired label */
#define LI_REL    11   /* class 11: the queued release's target */
#define LI_RW     12   /* class 4 */

static const unsigned char label_index[CGOV_LABELS] = {
    69, 70, 71, 72, 73, 74, 75, 76, 77, 78, 79, 80, 81
};

/* The reference values; each step uses one no other step uses. */
#define REF_C1 0x12345678u
#define REF_C2 0x87654321u
#define REF_C3 0xc0de0003u
#define REF_C11 0xc0de0011u
#define REF_C4 0xc0de0004u

/* The released values. */
#define REL_A     0x5a000001u
#define REL_B     0x5b000002u
#define REL_P1    0x60000001u
#define REL_P2    0x60000002u
#define REL_ZERO  0x00000000u
#define REL_ONE   0x00000001u
#define REL_ONES  0xffffffffu
#define REL_BYTES 0x1a2b3c4du
#define REL_C11   0xb0b0b001u
#define REL_C4    0x4d4d0004u

/* The PPU's markers. */
#define MARK_BELOW   0xb1000001u
#define MARK_A       0xb1000002u
#define MARK_MID     0xb1000003u
#define MARK_B       0xb1000004u
#define MARK_ABOVE   0xb1000005u
#define MARK_PERSIST 0xb1000006u
#define MARK_ZERO    0x77777777u
#define MARK_ONE     0x88888888u
#define MARK_ONES    0x99999999u
#define MARK_BYTES   0xa0a0a0a0u
#define MARK_REL     0xbbbbbbbbu
#define MARK_RW      0xddddddddu

/* The value step 10's acquire waits for, which the PPU writes into the
 * acquired label before it queues the acquire. */
#define ACQ_VALUE 0x11111111u

static unsigned int result[CGOV_WORDS] __attribute__((aligned(128)));
static gcmContextData *context;
static gcmControlRegister *control;
static volatile u32 *label[CGOV_LABELS];
static unsigned int first_fail;

static unsigned int hdr(unsigned int method, unsigned int count)
{
    return (count << COUNT_SHIFT) | method;
}

/* The address of the next command word. */
static volatile u32 *here(void)
{
    return (volatile u32 *)context->current;
}

static void emit(u32 word)
{
    *context->current++ = word;
}

static u32 offset_of(volatile u32 *at)
{
    u32 off = 0;
    rsxAddressToOffset((void *)at, &off);
    return off;
}

/* Poll word for want. Returns the poll count, and 0 through seen when
 * the value was there, 1 when the poll ran out. */
static unsigned int poll_eq(volatile u32 *word, u32 want, unsigned int *seen)
{
    unsigned int i;

    for (i = 0; i < MAX_POLLS; i++) {
        if (*word == want)
            break;
    }
    *seen = (*word == want) ? 0 : 1;
    return i;
}

/* Poll word until it is no longer avoid, for a step whose landed value
 * is itself the question. */
static unsigned int poll_ne(volatile u32 *word, u32 avoid, unsigned int *seen)
{
    unsigned int i;

    for (i = 0; i < MAX_POLLS; i++) {
        if (*word != avoid)
            break;
    }
    *seen = (*word != avoid) ? 0 : 1;
    return i;
}

/* Poll until the RSX's get word meets put: the stream has drained. */
static unsigned int poll_drain(unsigned int *seen)
{
    unsigned int i;

    for (i = 0; i < MAX_POLLS; i++) {
        if (control->get == control->put)
            break;
    }
    *seen = (control->get == control->put) ? 0 : 1;
    return i;
}

/* Records the label snapshot after step s + 3. */
static void snapshot(unsigned int s)
{
    unsigned int i;

    for (i = 0; i < CGOV_LABELS; i++)
        result[W_SNAP(s, i)] = *label[i];
}

/* Flushes, polls word for want, and records step k (0-based). Nonzero
 * when the poll ran out. */
static int step_eq(unsigned int k, volatile u32 *word, u32 want)
{
    unsigned int seen;
    unsigned int polls;

    rsxFlushBuffer(context);
    polls = poll_eq(word, want, &seen);
    result[W_LAST_STEP] = k + 1;
    result[W_STEP_SEEN(k)] = seen;
    result[W_STEP_WORD(k)] = *word;
    result[W_STEP_POLLS(k)] = polls;
    if (seen && first_fail == 0)
        first_fail = k + 1;
    return (int)seen;
}

/* Same, for a step whose landed value is the question. */
static int step_ne(unsigned int k, volatile u32 *word, u32 avoid)
{
    unsigned int seen;
    unsigned int polls;

    rsxFlushBuffer(context);
    polls = poll_ne(word, avoid, &seen);
    result[W_LAST_STEP] = k + 1;
    result[W_STEP_SEEN(k)] = seen;
    result[W_STEP_WORD(k)] = *word;
    result[W_STEP_POLLS(k)] = polls;
    if (seen && first_fail == 0)
        first_fail = k + 1;
    return (int)seen;
}

static void set_offset(unsigned int li)
{
    emit(hdr(NV406ETCL_SEMAPHORE_OFFSET, 1));
    emit(label_index[li] * LABEL_STRIDE);
}

static void release(u32 value)
{
    emit(hdr(NV406ETCL_SEMAPHORE_RELEASE, 1));
    emit(value);
}

static void set_ref(u32 value)
{
    emit(hdr(NV406ETCL_SET_REF, 1));
    emit(value);
}

static void select_semaphore_dma(u32 handle)
{
    emit(hdr(NV406ETCL_SET_CTX_DMA_SEMAPHORE, 1));
    emit(handle);
}

int main(void)
{
    sys_mem_addr_t host = 0;
    unsigned long long label0;
    unsigned int i;
    unsigned int seen;
    int acquire_failed;
    s32 rc;

    rc = sysMemoryAllocate(HOST_SIZE, SYS_MEMORY_PAGE_SIZE_1M, &host);
    result[W_ALLOC_RC] = (unsigned int)rc;
    if (rc != 0) {
        result[W_RSXINIT_RC] = 0xffffffffu;
        cgov_write_frame(result, sizeof(result));
        return 1;
    }
    rc = rsxInit(&context, CMD_SIZE, HOST_SIZE, (void *)(unsigned long)host);
    result[W_RSXINIT_RC] = (unsigned int)rc;
    if (rc != 0) {
        cgov_write_frame(result, sizeof(result));
        return 1;
    }

    control = gcmGetControlRegister();

    /* class 17: label 0, the control register, and each label's
     * distance from label 0. */
    label0 = (unsigned long long)(unsigned long)gcmGetLabelAddress(0);
    result[W_LABEL0_HI] = (unsigned int)(label0 >> 32);
    result[W_LABEL0_LO] = (unsigned int)label0;
    result[W_CTRL_HI] = (unsigned int)(((unsigned long long)(unsigned long)control) >> 32);
    result[W_CTRL_LO] = (unsigned int)(unsigned long)control;
    for (i = 0; i < CGOV_LABELS; i++) {
        label[i] = (volatile u32 *)gcmGetLabelAddress(label_index[i]);
        result[W_LABEL_DIST(i)] = (unsigned int)
            ((unsigned long long)(unsigned long)label[i] - label0);
        *label[i] = 0xd0000000u | label_index[i];
    }

    /* 1 (class 1): the PPU clears the reference word, then one SET_REF
     * of a value with a different nonzero byte in each byte. */
    control->ref = 0;
    set_ref(REF_C1);
    step_eq(0, &control->ref, REF_C1);

    /* 2 (class 2): a reference value with the top bit set. */
    set_ref(REF_C2);
    step_eq(1, &control->ref, REF_C2);

    /* 3 (class 3): select the read-only semaphore object, before the
     * releases of classes 5 to 10, and set the reference behind it to
     * show whether the channel still executes methods. */
    select_semaphore_dma(DMA_SEMAPHORE_R);
    set_ref(REF_C3);
    step_eq(2, &control->ref, REF_C3);
    snapshot(0);

    /* 4 (class 5): the offset switched between two labels from one
     * release to the next, with marked neighbours around them. */
    *label[LI_BELOW] = MARK_BELOW;
    *label[LI_A] = MARK_A;
    *label[LI_MID] = MARK_MID;
    *label[LI_B] = MARK_B;
    *label[LI_ABOVE] = MARK_ABOVE;
    set_offset(LI_A);
    release(REL_A);
    set_offset(LI_B);
    release(REL_B);
    step_eq(3, label[LI_B], REL_B);
    snapshot(1);

    /* 5 (class 6): a second release with no offset method between it
     * and the first. */
    *label[LI_PERSIST] = MARK_PERSIST;
    set_offset(LI_PERSIST);
    release(REL_P1);
    release(REL_P2);
    step_eq(4, label[LI_PERSIST], REL_P2);
    snapshot(2);

    /* 6 (class 7): a release of zero into a label the PPU filled with a
     * nonzero marker. */
    *label[LI_ZERO] = MARK_ZERO;
    set_offset(LI_ZERO);
    release(REL_ZERO);
    step_eq(5, label[LI_ZERO], REL_ZERO);
    snapshot(3);

    /* 7 (class 8): the smallest nonzero value. */
    *label[LI_ONE] = MARK_ONE;
    set_offset(LI_ONE);
    release(REL_ONE);
    step_eq(6, label[LI_ONE], REL_ONE);
    snapshot(4);

    /* 8 (class 9): all ones. */
    *label[LI_ONES] = MARK_ONES;
    set_offset(LI_ONES);
    release(REL_ONES);
    step_eq(7, label[LI_ONES], REL_ONES);
    snapshot(5);

    /* 9 (class 10): a different byte in each byte; the poll waits for
     * the marker to go, since whether it lands byte-swapped is the
     * question. */
    *label[LI_BYTES] = MARK_BYTES;
    set_offset(LI_BYTES);
    release(REL_BYTES);
    step_ne(8, label[LI_BYTES], MARK_BYTES);
    snapshot(6);

    /* class 16: the control register once the stream has drained, read
     * as raw words, against the IO offset of the end of the commands
     * written so far. */
    result[W_C16_POLLS] = poll_drain(&seen);
    result[W_C16_SEEN] = seen;
    result[W_C16_PUT] = control->put;
    result[W_C16_GET] = control->get;
    result[W_C16_REF] = control->ref;
    result[W_C16_IOOFF] = offset_of(here());

    /* 10 (class 11): an acquire of the value the label already holds,
     * with a release into a different label and a set reference queued
     * right behind it. */
    *label[LI_ACQ] = ACQ_VALUE;
    *label[LI_REL] = MARK_REL;
    result[W_C11_ACQ_READBACK] = *label[LI_ACQ];
    set_offset(LI_ACQ);
    result[W_C11_ACQ_HDR_OFF] = offset_of(here());
    emit(hdr(NV406ETCL_SEMAPHORE_ACQUIRE, 1));
    emit(ACQ_VALUE);
    result[W_C11_AFTER_ARG_OFF] = offset_of(here());
    set_offset(LI_REL);
    release(REL_C11);
    set_ref(REF_C11);
    acquire_failed = step_eq(9, label[LI_REL], REL_C11);
    result[W_C11_REF_POLLS] = poll_eq(&control->ref, REF_C11, &seen);
    result[W_C11_REF_SEEN] = seen;
    result[W_C11_REF_WORD] = control->ref;
    if (seen) {
        acquire_failed = 1;
        if (first_fail == 0)
            first_fail = 10;
    }
    result[W_C11_DRAIN_POLLS] = poll_drain(&seen);
    result[W_C11_DRAIN_SEEN] = seen;
    result[W_C11_GET] = control->get;
    result[W_C11_PUT] = control->put;
    snapshot(7);

    /* 11 (class 4): select the read-write semaphore object, release
     * again, then a fresh set reference, with get and put on either
     * side of the flush. */
    *label[LI_RW] = MARK_RW;
    result[W_C4_GET_BEFORE] = control->get;
    result[W_C4_PUT_BEFORE] = control->put;
    select_semaphore_dma(DMA_SEMAPHORE_RW);
    set_offset(LI_RW);
    release(REL_C4);
    set_ref(REF_C4);
    step_eq(10, label[LI_RW], REL_C4);
    result[W_C4_REF_POLLS] = poll_eq(&control->ref, REF_C4, &seen);
    result[W_C4_REF_SEEN] = seen;
    result[W_C4_REF_WORD] = control->ref;
    if (seen && first_fail == 0)
        first_fail = 11;
    result[W_C4_GET_AFTER] = control->get;
    result[W_C4_PUT_AFTER] = control->put;
    snapshot(8);

    /* The final drain, and the safety cleanup: the awaited value goes
     * into the acquired label again, so the channel is never left
     * parked on an acquire when the process exits. */
    result[W_FINAL_DRAIN_POLLS] = poll_drain(&seen);
    result[W_FINAL_DRAIN_SEEN] = seen;
    result[W_FINAL_GET] = control->get;
    result[W_FINAL_PUT] = control->put;
    if (acquire_failed || seen) {
        *label[LI_ACQ] = ACQ_VALUE;
        result[W_CLEANUP_RAN] = 1;
        result[W_CLEANUP_POLLS] = poll_drain(&seen);
        result[W_CLEANUP_SEEN] = seen;
        result[W_CLEANUP_GET] = control->get;
        result[W_CLEANUP_PUT] = control->put;
    }

    result[W_FIRST_FAIL] = first_fail;
    cgov_write_frame(result, sizeof(result));
    return 0;
}
