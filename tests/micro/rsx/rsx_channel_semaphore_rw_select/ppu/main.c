/* PPU program: brings up an RSX context through libgcm, then asks
 * whether the channel object (class 0x406E) executes methods again
 * after a select of the read-write semaphore DMA object, 0x66606660.
 *
 * The program writes command words by hand into libgcm's command buffer
 * and flushes with rsxFlushBuffer once a step. Each step ends with a
 * method the PPU can see land: a SET_REF (0x50) of a fresh value, polled
 * in the control register's reference word, or a semaphore release
 * (0x6C) polled in a user label. After each step's poll the program
 * records the control register's get and put words.
 *
 *   1  SET_REF of REF_1: the channel executes methods
 *   2  select the read-write object, then SET_REF of REF_2 in the same
 *      flush
 *   3  SET_REF of REF_3 alone, in a flush of its own
 *   4  semaphore offset of label 69, release of REL_4
 *
 * Then a final poll for get to meet put.
 *
 * The program sends no semaphore acquire and no second semaphore DMA
 * select: see tests/micro/console_crashes.md. Every poll is bounded, so
 * a channel that executes nothing more only costs each later step its
 * timeout.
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
#define LABEL_INDEX  69

/* The read-write semaphore DMA object handle, as RPCS3's gcm_enums.h
 * names it: CELL_GCM_CONTEXT_DMA_SEMAPHORE_RW. */
#define DMA_SEMAPHORE_RW 0x66606660u

#define REF_1  0x5e1e0001u
#define REF_2  0x5e1e0002u
#define REF_3  0x5e1e0003u
#define REL_4  0x5e1e0004u
#define MARK_4 0xd4d4d4d4u

/* Frame layout (the manifest's comment lists the same words). */
#define STEPS        4
#define W_ALLOC_RC   0
#define W_RSXINIT_RC 1
#define W_LAST_STEP  2
#define W_LABEL_PRE  3
#define W_STEP(k)    (4 + 5 * (k))
#define W_DRAIN_SEEN (4 + 5 * STEPS)
#define W_DRAIN_GET  (W_DRAIN_SEEN + 1)
#define W_DRAIN_PUT  (W_DRAIN_SEEN + 2)
#define W_DRAIN_POLL (W_DRAIN_SEEN + 3)
#define WORDS        (W_DRAIN_SEEN + 4)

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

/* Flushes, polls word for want, and records step k (0-based) as five
 * words: 0 when want landed or 1 when the poll ran out, the word as
 * read, get, put, and the poll count. */
static void step(unsigned int k, volatile u32 *word, u32 want)
{
    unsigned int i;
    unsigned int base = W_STEP(k);

    rsxFlushBuffer(context);
    for (i = 0; i < MAX_POLLS; i++) {
        if (*word == want)
            break;
    }
    result[base] = (*word == want) ? 0 : 1;
    result[base + 1] = *word;
    result[base + 2] = control->get;
    result[base + 3] = control->put;
    result[base + 4] = i;
    result[W_LAST_STEP] = k + 1;
}

int main(void)
{
    sys_mem_addr_t host = 0;
    volatile u32 *label;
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
    *label = MARK_4;
    result[W_LABEL_PRE] = *label;
    control->ref = 0;

    emit_method(NV406ETCL_SET_REF, REF_1);
    step(0, &control->ref, REF_1);

    emit_method(NV406ETCL_SET_CTX_DMA_SEMAPHORE, DMA_SEMAPHORE_RW);
    emit_method(NV406ETCL_SET_REF, REF_2);
    step(1, &control->ref, REF_2);

    emit_method(NV406ETCL_SET_REF, REF_3);
    step(2, &control->ref, REF_3);

    emit_method(NV406ETCL_SEMAPHORE_OFFSET, LABEL_INDEX * LABEL_STRIDE);
    emit_method(NV406ETCL_SEMAPHORE_RELEASE, REL_4);
    step(3, label, REL_4);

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
