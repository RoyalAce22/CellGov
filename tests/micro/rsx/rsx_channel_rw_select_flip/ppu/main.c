/* PPU program: brings up an RSX context through libgcm with one display
 * buffer, selects the read-write semaphore DMA object 0x66606660 on the
 * channel object (class 0x406E), and then asks whether a flip that
 * libgcm queues in a later flush still completes.
 *
 * The program writes the channel methods by hand into libgcm's command
 * buffer and flushes with rsxFlushBuffer once a step:
 *
 *   1  SET_REF (0x50) of REF_1: the channel executes methods
 *   2  select the read-write object, then SET_REF of REF_2 in the same
 *      flush
 *   3  gcmResetFlipStatus, then gcmSetFlip of display buffer 0; the
 *      program polls gcmGetFlipStatus for DONE
 *
 * Then a final poll for get to meet put. The program records the
 * command words gcmSetFlip wrote, so CellGov can replay the same words.
 *
 * The program sends no semaphore acquire and no select of the read-only
 * object 0x66616661: see tests/micro/console_crashes.md. The words
 * gcmSetFlip writes hold a semaphore DMA select of 0x56616661; a first
 * run that recorded eight of them exited clean. Every poll is bounded.
 */

#include <sys/memory.h>
#include <sys/process.h>
#include <rsx/gcm_sys.h>
#include <rsx/nv40.h>
#include <rsx/rsx.h>

#include "cgov_out.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define HOST_SIZE  (1024 * 1024)
#define CMD_SIZE   0x10000
#define MAX_POLLS  100000u
#define FLIP_POLLS 20000000u
#define BUFFER_ID  0

#define COUNT_SHIFT 18

/* The display buffer covers the largest output mode, 1080p, so it fits
 * whatever mode the XMB left the video output in. */
#define DISPLAY_WIDTH  1920u
#define DISPLAY_HEIGHT 1080u

#define FLIP_STATUS_DONE 0u

/* The read-write semaphore DMA object handle, as RPCS3's gcm_enums.h
 * names it: CELL_GCM_CONTEXT_DMA_SEMAPHORE_RW. */
#define DMA_SEMAPHORE_RW 0x66606660u

#define REF_1 0x5e1e0001u
#define REF_2 0x5e1e0002u

/* Frame layout (the manifest's comment lists the same words). */
#define FLIP_WORDS    32
#define W_ALLOC_RC    0
#define W_RSXINIT_RC  1
#define W_DISPLAY_RC  2
#define W_LAST_STEP   3
#define W_STEP(k)     (4 + 5 * (k))
#define W_RESET       14
#define W_FLIP_RC     15
#define W_FLIP_DONE   16
#define W_FLIP_STATUS 17
#define W_FLIP_GET    18
#define W_FLIP_PUT    19
#define W_FLIP_POLLS  20
#define W_FLIP_COUNT  21
#define W_FLIP_WORD   22
#define W_DRAIN_SEEN  (W_FLIP_WORD + FLIP_WORDS)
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

static int finish(void)
{
    cgov_write_frame(result, sizeof(result));
    return 0;
}

int main(void)
{
    sys_mem_addr_t host = 0;
    void *buffer;
    u32 *before;
    u32 offset = 0;
    u32 pitch;
    unsigned int i, n;
    s32 rc;

    rc = sysMemoryAllocate(HOST_SIZE, SYS_MEMORY_PAGE_SIZE_1M, &host);
    result[W_ALLOC_RC] = (unsigned int)rc;
    if (rc != 0)
        return finish();
    rc = rsxInit(&context, CMD_SIZE, HOST_SIZE, (void *)(unsigned long)host);
    result[W_RSXINIT_RC] = (unsigned int)rc;
    if (rc != 0)
        return finish();
    control = gcmGetControlRegister();

    pitch = DISPLAY_WIDTH * 4;
    buffer = rsxMemalign(64, pitch * DISPLAY_HEIGHT);
    rc = -1;
    if (buffer != 0 && gcmAddressToOffset(buffer, &offset) == 0)
        rc = gcmSetDisplayBuffer(BUFFER_ID, offset, pitch, DISPLAY_WIDTH, DISPLAY_HEIGHT);
    result[W_DISPLAY_RC] = (unsigned int)rc;
    if (rc != 0)
        return finish();
    gcmSetFlipMode(GCM_FLIP_VSYNC);
    control->ref = 0;

    emit_method(NV406ETCL_SET_REF, REF_1);
    step(0, &control->ref, REF_1);

    emit_method(NV406ETCL_SET_CTX_DMA_SEMAPHORE, DMA_SEMAPHORE_RW);
    emit_method(NV406ETCL_SET_REF, REF_2);
    step(1, &control->ref, REF_2);

    gcmResetFlipStatus();
    result[W_RESET] = gcmGetFlipStatus();
    before = context->current;
    result[W_FLIP_RC] = (unsigned int)gcmSetFlip(context, BUFFER_ID);
    n = (unsigned int)(context->current - before);
    result[W_FLIP_COUNT] = n;
    for (i = 0; i < n && i < FLIP_WORDS; i++)
        result[W_FLIP_WORD + i] = before[i];
    rsxFlushBuffer(context);
    for (i = 0; i < FLIP_POLLS; i++) {
        if (gcmGetFlipStatus() == FLIP_STATUS_DONE)
            break;
    }
    result[W_FLIP_STATUS] = gcmGetFlipStatus();
    result[W_FLIP_DONE] = (result[W_FLIP_STATUS] == FLIP_STATUS_DONE) ? 0 : 1;
    result[W_FLIP_GET] = control->get;
    result[W_FLIP_PUT] = control->put;
    result[W_FLIP_POLLS] = i;
    result[W_LAST_STEP] = 3;

    for (i = 0; i < MAX_POLLS; i++) {
        if (control->get == control->put)
            break;
    }
    result[W_DRAIN_SEEN] = (control->get == control->put) ? 0 : 1;
    result[W_DRAIN_GET] = control->get;
    result[W_DRAIN_PUT] = control->put;
    result[W_DRAIN_POLL] = i;
    return finish();
}
