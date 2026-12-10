/* PPU program: brings up an RSX context through libgcm, selects the
 * read-write semaphore DMA object 0x66606660 on the channel object
 * (class 0x406E), and then asks whether methods of the other classes
 * still take effect in later flushes.
 *
 * The program writes command words by hand into libgcm's command buffer
 * and flushes with rsxFlushBuffer once a step. Each step ends with a
 * method the PPU can see land, and its poll waits for the polled word to
 * leave the value it held before the flush. After each step's poll the
 * program records the control register's get and put words.
 *
 *   1  SET_REF (0x50) of REF_1: the channel executes methods
 *   2  select the read-write object, then SET_REF of REF_2 in the same
 *      flush
 *   3  the 3D class's back-end semaphore offset (0x1D6C) of label 70,
 *      then its back-end release (0x1D70) of REL_3
 *   4  the driver-queue method of head slot 2 (0xE948) with argument 5;
 *      the polled word is head slot 2's flag word in the driver-info
 *      block
 *
 * Then a final poll for get to meet put.
 *
 * Every driver-info address comes from label 0: the block starts
 * 0x100000 bytes below gcmGetLabelAddress(0). The program only reads
 * the block. It checks the block's version and channel words before it
 * sends step 4, and sends nothing more when they differ.
 *
 * The program sends no semaphore acquire, no second semaphore DMA select
 * and no flip: see tests/micro/console_crashes.md. Every poll is
 * bounded, so a method that does not take effect only costs its step
 * the timeout.
 */

#include <sys/memory.h>
#include <sys/process.h>
#include <rsx/gcm_sys.h>
#include <rsx/nv40.h>
#include <rsx/rsx.h>

#include "cgov_out.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define HOST_SIZE (1024 * 1024)
#define CMD_SIZE  0x10000
#define MAX_POLLS 100000u

#define COUNT_SHIFT  18
#define LABEL_STRIDE 0x10
#define LABEL_INDEX  70

/* The read-write semaphore DMA object handle, as RPCS3's gcm_enums.h
 * names it: CELL_GCM_CONTEXT_DMA_SEMAPHORE_RW. */
#define DMA_SEMAPHORE_RW 0x66606660u

/* The 3D class's back-end semaphore pair, as the rsx_fifo_forms probe
 * sends it. */
#define SET_BE_SEMAPHORE_OFFSET 0x1D6Cu
#define BE_SEMAPHORE_RELEASE    0x1D70u

/* The driver-queue method of head slot h is 0xE940 + 4 * h. */
#define GCM_DRIVER_QUEUE 0xE940u
#define QUEUE_HEAD       2u
#define QUEUE_ARG        5u

/* The driver-info block, as the rsx_driver_queue_flags probe reads it. */
#define DI_BELOW_LABEL0 0x100000u
#define DI_VERSION_OFF  0x0000u
#define DI_CHANNEL_OFF  0x000Cu
#define DI_HEAD_FLAGS   0x10C0u
#define DI_HEAD_STRIDE  0x0040u
#define DI_VERSION      0x211u
#define DI_CHANNEL      1u

#define REF_1  0x5e1e0001u
#define REF_2  0x5e1e0002u
#define REL_3  0x5e1e0003u
#define MARK_3 0xd5d5d5d5u

/* Frame layout (the manifest's comment lists the same words). */
#define STEPS         4
#define W_ALLOC_RC    0
#define W_RSXINIT_RC  1
#define W_LAST_STEP   2
#define W_LABEL_PRE   3
#define W_DI_VERSION  4
#define W_DI_CHANNEL  5
#define W_STEP(k)     (6 + 6 * (k))
#define W_DRAIN_SEEN  (6 + 6 * STEPS)
#define W_DRAIN_GET   (W_DRAIN_SEEN + 1)
#define W_DRAIN_PUT   (W_DRAIN_SEEN + 2)
#define W_DRAIN_POLL  (W_DRAIN_SEEN + 3)
#define WORDS         (W_DRAIN_SEEN + 4)

static unsigned int result[WORDS] __attribute__((aligned(128)));
static gcmContextData *context;
static gcmControlRegister *control;

static unsigned int hdr(unsigned int method, unsigned int count)
{
    return (count << COUNT_SHIFT) | method;
}

static void emit_method(unsigned int method, u32 arg)
{
    *context->current++ = hdr(method, 1);
    *context->current++ = arg;
}

/* Flushes, polls word until it leaves its value before the flush, and
 * records step k (0-based) as six words: 0 when the word changed or 1
 * when the poll ran out, the word before the flush, the word as read,
 * get, put, and the poll count. */
static void step(unsigned int k, volatile u32 *word)
{
    unsigned int i;
    unsigned int base = W_STEP(k);
    u32 before = *word;

    rsxFlushBuffer(context);
    for (i = 0; i < MAX_POLLS; i++) {
        if (*word != before)
            break;
    }
    result[base] = (*word != before) ? 0 : 1;
    result[base + 1] = before;
    result[base + 2] = *word;
    result[base + 3] = control->get;
    result[base + 4] = control->put;
    result[base + 5] = i;
    result[W_LAST_STEP] = k + 1;
}

int main(void)
{
    sys_mem_addr_t host = 0;
    volatile u32 *label;
    volatile unsigned char *dinfo;
    unsigned int i;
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
    label = (volatile u32 *)gcmGetLabelAddress(LABEL_INDEX);
    dinfo = (volatile unsigned char *)((unsigned long)gcmGetLabelAddress(0) - DI_BELOW_LABEL0);
    *label = MARK_3;
    result[W_LABEL_PRE] = *label;
    result[W_DI_VERSION] = *(volatile u32 *)(dinfo + DI_VERSION_OFF);
    result[W_DI_CHANNEL] = *(volatile u32 *)(dinfo + DI_CHANNEL_OFF);
    control->ref = 0;

    emit_method(NV406ETCL_SET_REF, REF_1);
    step(0, &control->ref);

    emit_method(NV406ETCL_SET_CTX_DMA_SEMAPHORE, DMA_SEMAPHORE_RW);
    emit_method(NV406ETCL_SET_REF, REF_2);
    step(1, &control->ref);

    emit_method(SET_BE_SEMAPHORE_OFFSET, LABEL_INDEX * LABEL_STRIDE);
    emit_method(BE_SEMAPHORE_RELEASE, REL_3);
    step(2, label);

    if (result[W_DI_VERSION] == DI_VERSION && result[W_DI_CHANNEL] == DI_CHANNEL) {
        emit_method(GCM_DRIVER_QUEUE + 4u * QUEUE_HEAD, QUEUE_ARG);
        step(3, (volatile u32 *)(dinfo + DI_HEAD_FLAGS + DI_HEAD_STRIDE * QUEUE_HEAD));
    }

    for (i = 0; i < MAX_POLLS; i++) {
        if (control->get == control->put)
            break;
    }
    result[W_DRAIN_SEEN] = (control->get == control->put) ? 0 : 1;
    result[W_DRAIN_GET] = control->get;
    result[W_DRAIN_PUT] = control->put;
    result[W_DRAIN_POLL] = i;

    cgov_write_frame(result, sizeof(result));
    return 0;
}
