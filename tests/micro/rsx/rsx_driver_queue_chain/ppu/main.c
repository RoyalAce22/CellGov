/* PPU program: what a run of RSX driver-queue methods does to its head's
 * flag word when the PPU clears the word only once, before the run, and
 * what two driver-queue methods sent back to back do.
 *
 * It brings an RSX context up as rsx_driver_queue_flags does (a 1 MB
 * host area from the memory allocator, then rsxInit), and then writes
 * command words by hand through the context's current pointer and
 * flushes with rsxFlushBuffer. The stream holds only two kinds of
 * method: the driver-queue method 0xE940 + 4 * h for head slot h, and
 * the channel's set reference (NV406ETCL_SET_REF, 0x50), one of a fresh
 * value behind each flush so the program can tell when the channel has
 * gone past it. No semaphore method, no semaphore DMA object and no
 * flip: see tests/micro/console_crashes.md.
 *
 * Every driver-info address comes from label 0: the block starts
 * 0x100000 bytes below gcmGetLabelAddress(0).
 *
 * Per head slot the run has two parts, in this order:
 *   chain  the PPU clears the flag word to zero once, then sends every
 *          argument 0..31 in turn, each in its own flush, and reads the
 *          word before each method, as soon as its reference lands, and
 *          after a sleep;
 *   pair   the PPU clears the flag word to zero, then sends argument 32
 *          and argument 0xffffffff back to back in one flush, with one
 *          reference behind both, and reads the flag word and the words
 *          just below and just above it after a sleep.
 * At the end the PPU stores each head's flag word back as it found it.
 *
 * Steps, as W_FIRST_FAIL and W_TIMEOUT_STEP number them:
 *   1 sysMemoryAllocate   2 rsxInit   3 the sanity words
 *   4 sys_memory_get_page_attribute   5 room in the command buffer
 *   6 the reference poll behind a flush   7 the final get-reaches-put
 *     drain
 * Both parts need a PPU store into the block, so they run only when the
 * page-attribute answer grants read-write access.
 *
 * The frame layout is in manifest.toml.
 */

#include <sys/memory.h>
#include <sys/process.h>
#include <sys/tty.h>
#include <rsx/gcm_sys.h>
#include <rsx/rsx.h>

#include "cgov_out.h"
#include "cgov_lv2.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define HOST_SIZE   (1024 * 1024)
#define CMD_SIZE    0x20000
#define MAX_POLLS   1000000u
#define DRAIN_POLLS 1000000u

/* At least one millisecond, in microseconds. */
#define SLEEP_US 2000

/* The driver-info block, as rsx_driver_queue_flags reads it. */
#define DI_BELOW_LABEL0 0x100000u
#define DI_VERSION_OFF  0x0000u
#define DI_CHANNEL_OFF  0x000Cu
#define DI_HEAD_FLAGS   0x10C0u
#define DI_HEAD_STRIDE  0x0040u
#define DI_VERSION      0x211u
#define DI_CHANNEL      1u

#define GCM_DRIVER_QUEUE 0xE940u
#define SET_REF          0x0050u
#define COUNT_SHIFT      18

/* The first set-reference value; flush f uses FIRST_REF + f. */
#define FIRST_REF 0x100u

#define NO_METHOD 0xFFFFFFFFu

/* Shape of the run. */
#define DQ_HEADS        8
#define DQ_CHAIN        32
#define DQ_PAIR_ARG0    32u
#define DQ_PAIR_ARG1    0xFFFFFFFFu
#define DQ_FLUSHES_HEAD (DQ_CHAIN + 1)
#define DQ_FLUSHES      (DQ_HEADS * DQ_FLUSHES_HEAD)

/* Header. */
#define W_ALLOC_RC        0
#define W_RSXINIT_RC      1
#define W_LABEL0_ADDR     2
#define W_DRIVER_INFO     3
#define W_DI_VERSION      4
#define W_DI_CHANNEL      5
#define W_SANITY_OK       6
#define W_PAGE_ATTR_RC    7
#define W_PA_ATTR_HI      8
#define W_PA_ATTR_LO      9
#define W_PA_RIGHT_HI    10
#define W_PA_RIGHT_LO    11
#define W_PA_PAGE_SIZE   12
#define W_PA_PAD         13
#define W_WRITABLE       14
#define W_SKIPPED        15
#define W_SKIP_REASON    16
#define W_FIRST_FAIL     17
#define W_TIMEOUT_STEP   18
#define W_TIMEOUT_HEAD   19
#define W_TIMEOUT_ARG    20
#define W_TIMEOUT_FLUSH  21
#define W_METHODS_SENT   22
#define W_HEADS_DONE     23
#define W_RESTORED       24
#define W_DRAIN_OK       25
#define W_PA_ADDR        26
#define W_REF_FIRST      27
#define DQ_HEADER_WORDS  28

/* Chain records: head h, argument i at W_CHAIN(h, i). */
#define W_CHAINS          DQ_HEADER_WORDS
#define DQ_CHAIN_WORDS    5
#define W_CHAIN(h, i)     (W_CHAINS + DQ_CHAIN_WORDS * (DQ_CHAIN * (h) + (i)))

/* Pair records: head h at W_PAIR(h). */
#define W_PAIRS           (W_CHAINS + DQ_CHAIN_WORDS * DQ_CHAIN * DQ_HEADS)
#define DQ_PAIR_WORDS     6
#define W_PAIR(h)         (W_PAIRS + DQ_PAIR_WORDS * (h))

/* The snapshot after the flag words were restored. */
#define W_END_SNAP        (W_PAIRS + DQ_PAIR_WORDS * DQ_HEADS)
#define DQ_SNAP_WORDS     (3 * DQ_HEADS)

/* The poll counts: one per flush, then the drain's. */
#define W_POLLS           (W_END_SNAP + DQ_SNAP_WORDS)
#define W_DRAIN_POLLS     (W_POLLS + DQ_FLUSHES)

/* The snapshot before any method, after the poll counts so that the
 * volatile block stays one contiguous region. */
#define W_START_SNAP      (W_DRAIN_POLLS + 1)

#define DQ_FRAME_WORDS    (W_START_SNAP + DQ_SNAP_WORDS)
#define DQ_FRAME_BYTES    (4 * DQ_FRAME_WORDS)

static volatile unsigned int result[DQ_FRAME_WORDS] __attribute__((aligned(128)));

static gcmContextData *context;
static gcmControlRegister *control;
static volatile unsigned char *dinfo;

static unsigned int ref_next = FIRST_REF;
static unsigned int methods_sent;

struct dq_page_attr {
    u64 attribute;
    u64 access_right;
    u32 page_size;
    u32 pad;
};

static void note_fail(unsigned int step)
{
    if (result[W_FIRST_FAIL] == 0)
        result[W_FIRST_FAIL] = step;
}

static volatile unsigned int *head_flag(unsigned int h)
{
    return (volatile unsigned int *)(dinfo + DI_HEAD_FLAGS + DI_HEAD_STRIDE * h);
}

static int room(unsigned int words)
{
    return context->current + words + 8 <= context->end;
}

static void emit(u32 word)
{
    *context->current++ = word;
}

static void note_timeout(unsigned int step, unsigned int h, u32 arg, unsigned int f)
{
    note_fail(step);
    result[W_TIMEOUT_STEP] = step;
    result[W_TIMEOUT_HEAD] = h;
    result[W_TIMEOUT_ARG] = arg;
    result[W_TIMEOUT_FLUSH] = f;
}

/* Flush f: the driver-queue methods of head h with the `n` arguments in
 * `args`, then a set reference of a fresh value. Polls the reference,
 * stores the flag word as soon as it landed at `at_ref` and after the
 * sleep at `after`. Returns nonzero when the run must stop. */
static int send_flush(unsigned int f, unsigned int h, const u32 *args, unsigned int n,
                      unsigned int at_ref, unsigned int after)
{
    volatile unsigned int *flag = head_flag(h);
    u32 want = ref_next++;
    unsigned int i, iters;

    if (!room(2 * n + 2)) {
        note_timeout(5, h, args[0], f);
        return 1;
    }
    for (i = 0; i < n; i++) {
        emit((1u << COUNT_SHIFT) | (GCM_DRIVER_QUEUE + 4u * h));
        emit(args[i]);
    }
    emit((1u << COUNT_SHIFT) | SET_REF);
    emit(want);
    rsxFlushBuffer(context);
    methods_sent += n;
    result[W_METHODS_SENT] = methods_sent;

    for (iters = 0; iters < MAX_POLLS; iters++) {
        if (control->ref == want)
            break;
    }
    result[W_POLLS + f] = iters;
    result[at_ref] = *flag;

    syscall1_noreturn(SYS_TIMER_USLEEP, SLEEP_US);
    result[after] = *flag;

    if (control->ref != want) {
        note_timeout(6, h, args[0], f);
        return 1;
    }
    return 0;
}

static void drain(void)
{
    unsigned int iters;

    for (iters = 0; iters < DRAIN_POLLS; iters++) {
        if (control->get == control->put)
            break;
    }
    result[W_DRAIN_POLLS] = iters;
    if (control->get == control->put) {
        result[W_DRAIN_OK] = 1;
    } else {
        result[W_DRAIN_OK] = 0;
        note_fail(7);
    }
}

static const u32 pair_args[2] = { DQ_PAIR_ARG0, DQ_PAIR_ARG1 };

int main(void)
{
    sys_mem_addr_t host = 0;
    struct dq_page_attr pa __attribute__((aligned(8)));
    volatile u32 *pa_words = (volatile u32 *)&pa;
    u32 orig[DQ_HEADS];
    u32 *label0;
    s32 rc;
    unsigned int h, i, stop = 0;

    result[W_TIMEOUT_HEAD] = NO_METHOD;
    result[W_TIMEOUT_ARG] = NO_METHOD;
    result[W_TIMEOUT_FLUSH] = NO_METHOD;
    result[W_REF_FIRST] = FIRST_REF;

    /* Step 1. */
    rc = sysMemoryAllocate(HOST_SIZE, SYS_MEMORY_PAGE_SIZE_1M, &host);
    result[W_ALLOC_RC] = (unsigned int)rc;
    if (rc != 0) {
        note_fail(1);
        cgov_write_frame(result, DQ_FRAME_BYTES);
        return 1;
    }

    /* Step 2. The RSX IO mapping holds the host area for the rest of the
     * process; process exit releases both it and the context. */
    rc = rsxInit(&context, CMD_SIZE, HOST_SIZE, (void *)(unsigned long)host);
    result[W_RSXINIT_RC] = (unsigned int)rc;
    if (rc != 0) {
        note_fail(2);
        cgov_write_frame(result, DQ_FRAME_BYTES);
        return 1;
    }
    control = gcmGetControlRegister();
    label0 = gcmGetLabelAddress(0);
    dinfo = (volatile unsigned char *)((unsigned long)label0 - DI_BELOW_LABEL0);
    result[W_LABEL0_ADDR] = (unsigned int)(unsigned long)label0;
    result[W_DRIVER_INFO] = (unsigned int)(unsigned long)dinfo;

    /* Step 3: the sanity words. A mismatch sends no method and stores
     * nothing into the block. */
    result[W_DI_VERSION] = *(volatile unsigned int *)(dinfo + DI_VERSION_OFF);
    result[W_DI_CHANNEL] = *(volatile unsigned int *)(dinfo + DI_CHANNEL_OFF);
    if (result[W_DI_VERSION] != DI_VERSION || result[W_DI_CHANNEL] != DI_CHANNEL) {
        result[W_SANITY_OK] = 0;
        note_fail(3);
        cgov_write_frame(result, DQ_FRAME_BYTES);
        return 0;
    }
    result[W_SANITY_OK] = 1;

    /* Step 4: may the PPU store into the page that holds the head flag
     * words? */
    for (i = 0; i < 6; i++)
        pa_words[i] = 0;
    result[W_PA_ADDR] = (unsigned int)(unsigned long)head_flag(0);
    rc = syscall2_s32(SYS_MEMORY_GET_PAGE_ATTRIBUTE,
                      (u64)(unsigned long)head_flag(0),
                      (u64)(unsigned long)&pa);
    result[W_PAGE_ATTR_RC] = (unsigned int)rc;
    result[W_PA_ATTR_HI] = pa_words[0];
    result[W_PA_ATTR_LO] = pa_words[1];
    result[W_PA_RIGHT_HI] = pa_words[2];
    result[W_PA_RIGHT_LO] = pa_words[3];
    result[W_PA_PAGE_SIZE] = pa_words[4];
    result[W_PA_PAD] = pa_words[5];

    if (rc != 0) {
        result[W_SKIP_REASON] = 1;
        note_fail(4);
    } else if ((pa.attribute & SYS_MEMORY_PROT_READ_WRITE) == 0) {
        result[W_SKIP_REASON] = 2;
    }
    result[W_WRITABLE] = result[W_SKIP_REASON] == 0;
    result[W_SKIPPED] = result[W_SKIP_REASON] != 0;
    if (!result[W_WRITABLE]) {
        cgov_write_frame(result, DQ_FRAME_BYTES);
        return 0;
    }

    for (h = 0; h < DQ_HEADS; h++) {
        volatile unsigned int *flag = head_flag(h);

        orig[h] = flag[0];
        result[W_START_SNAP + 3 * h + 0] = flag[-1];
        result[W_START_SNAP + 3 * h + 1] = flag[0];
        result[W_START_SNAP + 3 * h + 2] = flag[1];
    }

    for (h = 0; h < DQ_HEADS && !stop; h++) {
        volatile unsigned int *flag = head_flag(h);
        unsigned int f0 = DQ_FLUSHES_HEAD * h;

        /* The chain: one clear, then every bit index in turn. */
        *flag = 0;
        for (i = 0; i < DQ_CHAIN; i++) {
            u32 arg = i;

            result[W_CHAIN(h, i) + 0] = h;
            result[W_CHAIN(h, i) + 1] = arg;
            result[W_CHAIN(h, i) + 2] = *flag;
            if (send_flush(f0 + i, h, &arg, 1, W_CHAIN(h, i) + 3, W_CHAIN(h, i) + 4)) {
                stop = 1;
                break;
            }
        }
        if (stop)
            break;

        /* The pair: one clear, then two methods in one flush. */
        *flag = 0;
        result[W_PAIR(h) + 0] = h;
        result[W_PAIR(h) + 1] = *flag;
        if (send_flush(f0 + DQ_CHAIN, h, pair_args, 2, W_PAIR(h) + 2, W_PAIR(h) + 4)) {
            stop = 1;
            break;
        }
        result[W_PAIR(h) + 3] = flag[-1];
        result[W_PAIR(h) + 5] = flag[1];
        result[W_HEADS_DONE] = h + 1;
    }

    for (h = 0; h < DQ_HEADS; h++)
        *head_flag(h) = orig[h];
    result[W_RESTORED] = 1;
    for (h = 0; h < DQ_HEADS; h++) {
        volatile unsigned int *flag = head_flag(h);

        result[W_END_SNAP + 3 * h + 0] = flag[-1];
        result[W_END_SNAP + 3 * h + 1] = flag[0];
        result[W_END_SNAP + 3 * h + 2] = flag[1];
    }

    drain();

    cgov_write_frame(result, DQ_FRAME_BYTES);
    return 0;
}
