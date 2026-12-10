/* PPU program: brings up an RSX context through libgcm, then writes the
 * semaphore methods of the channel class (0x406E) and of the 3D class
 * (0x4097) by hand into libgcm's command buffer, to show whether the two
 * classes keep separate semaphore offset registers:
 *
 *   NV406E SEMAPHORE_OFFSET (0x64) and SEMAPHORE_RELEASE (0x6C)
 *   NV4097 SET_SEMAPHORE_OFFSET (0x1D6C) and BACK_END_WRITE_SEMAPHORE_RELEASE
 *   (0x1D70)
 *
 * With separate registers, each release lands at the offset its own class
 * set last. With one shared register, each release lands at the offset
 * that either class set last.
 *
 * Every offset the program sets is a user label index times the 16-byte
 * label stride, so it is 16-byte aligned and inside the semaphore block,
 * whichever way the console behaves. The program sends no semaphore
 * acquire and no semaphore DMA select: see tests/micro/console_crashes.md.
 *
 * Steps (each ends in a SET_REF sentinel; every poll is bounded):
 *   1  3D offset L_3D1, channel offset L_CH1, 3D release, channel release
 *   2  channel offset L_CH2, 3D offset L_3D2, channel release, 3D release
 *   3  one channel release and one 3D release, with no offset method in
 *      the flush: each lands at the offset its class set in step 2 under
 *      separate registers
 *
 * Each label holds a marker of its own before its step, so a missing or
 * stray write shows. After the sentinel and a drain, the program waits for
 * each released label to leave its marker, then reads it after a settling
 * delay, since a 3D release may land after the channel has moved on.
 *
 * Payload (big-endian u32 words):
 *   w0   sysMemoryAllocate rc     w1   rsxInit rc
 *   w2   the last step reached (0-3)
 *   w3   L_3D1 address - label 0 address    w4  L_CH1's
 *   w5   L_CH2's                            w6  L_3D2's
 *   w7 + 8k, step k (0-2):
 *        +0 0 = the sentinel reference was seen, 1 = timed out
 *        +1 0 = get met put after it, 1 = timed out
 *        +2 0 = the channel label left its marker, 1 = still marker
 *        +3 the channel label as read
 *        +4 0 = the 3D label left its marker, 1 = still marker
 *        +5 the 3D label as read
 *        +6 the channel label's poll count
 *        +7 the 3D label's poll count
 *      step 1's channel label is L_CH1 and its 3D label L_3D1; steps 2
 *      and 3 use L_CH2 and L_3D2.
 *   w31  L_3D1 after the last step     w32  L_CH1     w33  L_CH2
 *   w34  L_3D2
 *   w35  0 = get met put in the final drain, 1 = timed out
 *   w36  get        w37  put        w38  that drain's poll count
 */

#include <sys/memory.h>
#include <sys/process.h>
#include <rsx/gcm_sys.h>
#include <rsx/rsx.h>

#include "cgov_out.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define HOST_SIZE (1024 * 1024)
#define CMD_SIZE  0x10000
#define MAX_POLLS 100000u
#define SETTLE    200000u

#define COUNT_SHIFT  18
#define LABEL_STRIDE 0x10

#define SET_REFERENCE            0x0050
#define SEMAPHORE_OFFSET         0x0064
#define SEMAPHORE_RELEASE        0x006C
#define SET_BE_SEMAPHORE_OFFSET  0x1D6C
#define BE_SEMAPHORE_RELEASE     0x1D70

/* User labels, apart from the labels libgcm uses itself. */
#define L_3D1 90
#define L_CH1 91
#define L_CH2 92
#define L_3D2 93

#define STEPS    3
#define W_ALLOC  0
#define W_INIT   1
#define W_LAST   2
#define W_DIST   3
#define W_STEP(k) (7 + 8 * (k))
#define W_FINAL  31
#define W_DRAIN  35
#define WORDS    39

static unsigned int result[WORDS] __attribute__((aligned(128)));
static gcmContextData *context;
static gcmControlRegister *control;
static volatile u32 *label_3d1;
static volatile u32 *label_ch1;
static volatile u32 *label_ch2;
static volatile u32 *label_3d2;

static unsigned int hdr(unsigned int method, unsigned int count)
{
    return (count << COUNT_SHIFT) | method;
}

static void emit_method(unsigned int method, u32 arg)
{
    *context->current++ = hdr(method, 1);
    *context->current++ = arg;
}

static void ch_offset(unsigned int index)
{
    emit_method(SEMAPHORE_OFFSET, index * LABEL_STRIDE);
}

static void ch_release(u32 value)
{
    emit_method(SEMAPHORE_RELEASE, value);
}

static void d3_offset(unsigned int index)
{
    emit_method(SET_BE_SEMAPHORE_OFFSET, index * LABEL_STRIDE);
}

static void d3_release(u32 value)
{
    emit_method(BE_SEMAPHORE_RELEASE, value);
}

static unsigned int poll_ref(u32 want, unsigned int *seen)
{
    unsigned int i;

    for (i = 0; i < MAX_POLLS; i++) {
        if (control->ref == want)
            break;
    }
    *seen = (control->ref == want) ? 0 : 1;
    return i;
}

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

/* Spend time reading the control register, so a late 3D release lands. */
static void settle(void)
{
    unsigned int i;

    for (i = 0; i < SETTLE; i++) {
        if (control->get == control->put && control->ref == 0xffffffffu)
            break;
    }
}

/* Flushes the commands queued so far, waits for the sentinel reference and
 * the drain, then records step k (0-based): the channel label ch and the
 * 3D label d3, each against the marker it held before the flush. */
static void run_step(unsigned int k, u32 sentinel, volatile u32 *ch,
                     u32 ch_marker, volatile u32 *d3, u32 d3_marker)
{
    unsigned int seen;
    unsigned int base = W_STEP(k);

    emit_method(SET_REFERENCE, sentinel);
    rsxFlushBuffer(context);
    poll_ref(sentinel, &seen);
    result[base + 0] = seen;
    poll_drain(&seen);
    result[base + 1] = seen;
    result[base + 6] = poll_ne(ch, ch_marker, &seen);
    result[base + 2] = seen;
    result[base + 7] = poll_ne(d3, d3_marker, &seen);
    result[base + 4] = seen;
    settle();
    result[base + 3] = *ch;
    result[base + 5] = *d3;
    result[W_LAST] = k + 1;
}

int main(void)
{
    sys_mem_addr_t host = 0;
    unsigned long long label0;
    unsigned int seen;
    s32 rc;

    rc = sysMemoryAllocate(HOST_SIZE, SYS_MEMORY_PAGE_SIZE_1M, &host);
    result[W_ALLOC] = (unsigned int)rc;
    if (rc != 0) {
        result[W_INIT] = 0xffffffffu;
        cgov_write_frame(result, sizeof(result));
        return 1;
    }
    rc = rsxInit(&context, CMD_SIZE, HOST_SIZE, (void *)(unsigned long)host);
    result[W_INIT] = (unsigned int)rc;
    if (rc != 0) {
        cgov_write_frame(result, sizeof(result));
        return 1;
    }

    control = gcmGetControlRegister();
    label0 = (unsigned long long)(unsigned long)gcmGetLabelAddress(0);
    label_3d1 = (volatile u32 *)gcmGetLabelAddress(L_3D1);
    label_ch1 = (volatile u32 *)gcmGetLabelAddress(L_CH1);
    label_ch2 = (volatile u32 *)gcmGetLabelAddress(L_CH2);
    label_3d2 = (volatile u32 *)gcmGetLabelAddress(L_3D2);
    result[W_DIST + 0] = (unsigned int)
        ((unsigned long long)(unsigned long)label_3d1 - label0);
    result[W_DIST + 1] = (unsigned int)
        ((unsigned long long)(unsigned long)label_ch1 - label0);
    result[W_DIST + 2] = (unsigned int)
        ((unsigned long long)(unsigned long)label_ch2 - label0);
    result[W_DIST + 3] = (unsigned int)
        ((unsigned long long)(unsigned long)label_3d2 - label0);

    /* 1: the 3D offset first, then the channel offset, then the 3D
     * release, then the channel release. */
    *label_3d1 = 0xb1000001u;
    *label_ch1 = 0xb1000002u;
    d3_offset(L_3D1);
    ch_offset(L_CH1);
    d3_release(0x11223344u);
    ch_release(0x5b5b0001u);
    run_step(0, 0x5e1e0001u, label_ch1, 0xb1000002u, label_3d1, 0xb1000001u);

    /* 2: the mirror order. */
    *label_ch2 = 0xb2000001u;
    *label_3d2 = 0xb2000002u;
    ch_offset(L_CH2);
    d3_offset(L_3D2);
    ch_release(0x5c5c0002u);
    d3_release(0x55667788u);
    run_step(1, 0x5e1e0002u, label_ch2, 0xb2000001u, label_3d2, 0xb2000002u);

    /* 3: one release of each class with no offset method in the flush. */
    *label_ch2 = 0xb3000001u;
    *label_3d2 = 0xb3000002u;
    ch_release(0x3c3c0003u);
    d3_release(0x1d1d0004u);
    run_step(2, 0x5e1e0003u, label_ch2, 0xb3000001u, label_3d2, 0xb3000002u);

    result[W_FINAL + 0] = *label_3d1;
    result[W_FINAL + 1] = *label_ch1;
    result[W_FINAL + 2] = *label_ch2;
    result[W_FINAL + 3] = *label_3d2;
    result[W_DRAIN + 3] = poll_drain(&seen);
    result[W_DRAIN + 0] = seen;
    result[W_DRAIN + 1] = control->get;
    result[W_DRAIN + 2] = control->put;
    cgov_write_frame(result, sizeof(result));
    return 0;
}
