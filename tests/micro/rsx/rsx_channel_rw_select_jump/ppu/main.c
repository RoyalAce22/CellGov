/* PPU program: brings up an RSX context through libgcm, selects the
 * read-write semaphore DMA object 0x66606660 on the channel object
 * (class 0x406E), and then asks whether a JUMP in a later flush starts
 * the channel executing methods again.
 *
 * The program writes command words by hand into libgcm's command buffer
 * and flushes with rsxFlushBuffer once a step:
 *
 *   1  SET_REF (0x50) of REF_1: the channel executes methods
 *   2  select the read-write object, then SET_REF of REF_2 in the same
 *      flush
 *   3  an old-form JUMP (0x20000000 | offset) over two NO_OPERATION
 *      methods (0x100, argument 0) to a SET_REF of REF_3, with put right
 *      after it
 *   4  SET_REF of REF_4 alone, in a flush of its own
 *
 * The words the jump skips are no-ops, and put sits right after the
 * jump's target, so get stays inside the program's own commands whether
 * the channel follows the jump or runs straight on.
 *
 * The program sends no semaphore acquire and no second semaphore DMA
 * select: see tests/micro/console_crashes.md. Every poll is bounded.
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
#define JUMP         0x20000000u
#define NO_OPERATION 0x0100u

/* The read-write semaphore DMA object handle, as RPCS3's gcm_enums.h
 * names it: CELL_GCM_CONTEXT_DMA_SEMAPHORE_RW. */
#define DMA_SEMAPHORE_RW 0x66606660u

#define REF_1 0x5e1e0001u
#define REF_2 0x5e1e0002u
#define REF_3 0x5e1e0003u
#define REF_4 0x5e1e0004u

/* Frame layout (the manifest's comment lists the same words). */
#define STEPS        4
#define W_ALLOC_RC   0
#define W_RSXINIT_RC 1
#define W_LAST_STEP  2
#define W_JUMP_WORD  3
#define W_JUMP_AT    4
#define W_STEP(k)    (5 + 5 * (k))
#define W_DRAIN_SEEN (5 + 5 * STEPS)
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

static void emit(u32 word)
{
    *context->current++ = word;
}

static void emit_method(unsigned int method, u32 arg)
{
    emit(hdr(method, 1));
    emit(arg);
}

static u32 offset_of(u32 *at)
{
    u32 off = 0;
    rsxAddressToOffset((void *)at, &off);
    return off;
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
    u32 *p;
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
    control->ref = 0;

    emit_method(NV406ETCL_SET_REF, REF_1);
    step(0, &control->ref, REF_1);

    emit_method(NV406ETCL_SET_CTX_DMA_SEMAPHORE, DMA_SEMAPHORE_RW);
    emit_method(NV406ETCL_SET_REF, REF_2);
    step(1, &control->ref, REF_2);

    /* The jump word, two no-op methods (four words), then the target. */
    p = context->current;
    result[W_JUMP_AT] = offset_of(p);
    result[W_JUMP_WORD] = JUMP | offset_of(p + 5);
    emit(result[W_JUMP_WORD]);
    emit_method(NO_OPERATION, 0);
    emit_method(NO_OPERATION, 0);
    emit_method(NV406ETCL_SET_REF, REF_3);
    step(2, &control->ref, REF_3);

    emit_method(NV406ETCL_SET_REF, REF_4);
    step(3, &control->ref, REF_4);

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
