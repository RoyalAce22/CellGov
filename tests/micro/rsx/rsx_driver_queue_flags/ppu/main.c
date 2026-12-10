/* PPU program: what each RSX driver-queue method does to its head's
 * flag word in the driver-info block.
 *
 * It brings an RSX context up through libgcm as rsx_fifo_forms does
 * (a 1 MB host area from the memory allocator, then rsxInit), and then
 * writes command words by hand through the context's current pointer
 * and flushes with rsxFlushBuffer. The stream holds only two kinds of
 * method: the driver-queue method 0xE940 + 4 * h for head slot h, and
 * the channel's set reference (NV406ETCL_SET_REF, 0x50), one of a fresh
 * value behind every driver-queue method so the program can tell when
 * the channel has gone past it. No semaphore method, no semaphore DMA
 * object and no flip: see tests/micro/console_crashes.md.
 *
 * Every driver-info address comes from label 0: the block starts
 * 0x100000 bytes below gcmGetLabelAddress(0). No fixed absolute
 * address, and nothing reaches the control register or the label area
 * at one either.
 *
 * Per head slot the run covers four classes, in this order:
 *   1  every argument 0..31, each sent alone into a flag word the PPU
 *      has just cleared to zero;
 *   2  three arguments above 31 -- 32, the smallest; 37, whose low five
 *      bits are the nonzero bit index 5; and 0xffffffff, all ones --
 *      each into a word the PPU has just cleared;
 *   3  argument 0 into a word holding only the completed-flip bit
 *      0x80000000, as the PPU stored it;
 *   4  every argument 0..31 in turn with no clear between them, then
 *      argument 7 a second time, after it already took effect. Class 4
 *      is last because it leaves the word full.
 * Class 5, the neighbours, is the snapshot of all eight heads' flag
 * words and of the word just below and just above each, taken before
 * any method and again after each head's methods. Class 6, the timing,
 * is in every method record: the flag word as soon as the set reference
 * behind the method had landed, and again after a sleep of at least one
 * millisecond (sys_timer_usleep).
 *
 * Steps, as W_FIRST_FAIL and W_TIMEOUT_STEP number them:
 *   1 sysMemoryAllocate   2 rsxInit   3 the sanity words
 *   4 sys_memory_get_page_attribute   5 room in the command buffer
 *   6 the reference poll behind a method   7 the final get-reaches-put
 *     drain
 * Classes 1, 2 and 3 each need a PPU store into the block, so they run
 * only when the page-attribute answer grants read-write access;
 * W_SKIPPED and W_SKIP_REASON record it when they do not. Classes 4, 5
 * and 6 run either way.
 *
 * Every constant here fits in 32 bits, so the compiler builds each with
 * lis/ori and never with a 16-bit doubleword shift; the one 64-bit value
 * the program tests against, SYS_MEMORY_PROT_READ_WRITE, is 0x40000.
 *
 * The frame's word indices live in ppu/frame_layout.h, which
 * host_check.c checks against manifest.toml.
 */

#include <sys/memory.h>
#include <sys/process.h>
#include <sys/tty.h>
#include <rsx/gcm_sys.h>
#include <rsx/rsx.h>

#include "cgov_out.h"
#include "cgov_lv2.h"

#include "frame_layout.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define HOST_SIZE   (1024 * 1024)
#define CMD_SIZE    0x20000
#define MAX_POLLS   1000000u
#define DRAIN_POLLS 1000000u

/* At least one millisecond, in microseconds. */
#define SLEEP_US 2000

/* The driver-info block, as the repository's console probe and its ABI
 * module record it: it starts one MiB below label 0's address and runs
 * 0x12f8 bytes. Its version word is 0x211 and its hardware channel word
 * is 1 for a game. Head slot h's flag word is at 0x10c0 + 0x40 * h, and
 * the word's top bit is the completed-flip bit. */
#define DI_BELOW_LABEL0 0x100000u
#define DI_VERSION_OFF  0x0000u
#define DI_CHANNEL_OFF  0x000Cu
#define DI_HEAD_FLAGS   0x10C0u
#define DI_HEAD_STRIDE  0x0040u
#define DI_VERSION      0x211u
#define DI_CHANNEL      1u

/* GCM_DRIVER_QUEUE, the eight driver methods 0xe940..0xe95c, and the
 * channel's set reference. A method header is count << 18 | method. */
#define GCM_DRIVER_QUEUE 0xE940u
#define SET_REF          0x0050u
#define COUNT_SHIFT      18

/* The first set-reference value; method m uses FIRST_REF + m, and no
 * other step writes the reference. */
#define FIRST_REF 0x100u

#define NO_METHOD 0xFFFFFFFFu

static volatile unsigned int result[DQ_FRAME_WORDS] __attribute__((aligned(128)));

static gcmContextData *context;
static gcmControlRegister *control;
static volatile unsigned char *dinfo;

static unsigned int ref_next = FIRST_REF;
static unsigned int methods_sent;

/* sys_memory_get_page_attribute's 24-byte answer. Its six words go into
 * the frame raw, so the capture carries whatever the kernel wrote even
 * where a name here is wrong. */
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

/* All eight heads' flag words, and the word just below and just above
 * each, into the snapshot at `base`. */
static void snapshot(unsigned int base)
{
    unsigned int h;

    for (h = 0; h < DQ_HEADS; h++) {
        volatile unsigned int *flag = head_flag(h);

        result[W_SNAP_BELOW(base, h)] = flag[-1];
        result[W_SNAP_FLAG(base, h)] = flag[0];
        result[W_SNAP_ABOVE(base, h)] = flag[1];
    }
}

/* Room for `words` more command words, keeping clear of the end at
 * which libgcm's own callback would take over. */
static int room(unsigned int words)
{
    return context->current + words + 8 <= context->end;
}

static void emit(u32 word)
{
    *context->current++ = word;
}

/* Record m: head h's driver-queue method with argument `arg`, then a set
 * reference of a fresh value. Flushes, polls the reference, and reads
 * the head's flag word before the method, as soon as the reference
 * landed, and again after the sleep. Returns nonzero when the run must
 * stop: no room in the command buffer, or the poll timed out. */
static int send_method(unsigned int m, unsigned int h, u32 arg)
{
    volatile unsigned int *flag = head_flag(h);
    u32 want = ref_next++;
    unsigned int iters;

    result[W_M_HEAD(m)] = h;
    result[W_M_ARG(m)] = arg;
    result[W_M_BEFORE(m)] = *flag;

    if (!room(4)) {
        note_fail(5);
        result[W_TIMEOUT_STEP] = 5;
        result[W_TIMEOUT_HEAD] = h;
        result[W_TIMEOUT_ARG] = arg;
        result[W_TIMEOUT_METHOD] = m;
        return 1;
    }

    emit((1u << COUNT_SHIFT) | (GCM_DRIVER_QUEUE + 4u * h));
    emit(arg);
    emit((1u << COUNT_SHIFT) | SET_REF);
    emit(want);
    rsxFlushBuffer(context);
    methods_sent++;
    result[W_METHODS_SENT] = methods_sent;

    for (iters = 0; iters < MAX_POLLS; iters++) {
        if (control->ref == want)
            break;
    }
    result[W_M_POLLS(m)] = iters;
    result[W_M_REF(m)] = *flag;

    syscall1_noreturn(SYS_TIMER_USLEEP, SLEEP_US);
    result[W_M_SLEEP(m)] = *flag;

    if (control->ref != want) {
        note_fail(6);
        result[W_TIMEOUT_STEP] = 6;
        result[W_TIMEOUT_HEAD] = h;
        result[W_TIMEOUT_ARG] = arg;
        result[W_TIMEOUT_METHOD] = m;
        return 1;
    }
    return 0;
}

/* Bounded wait for the channel to reach put, so the run leaves no
 * command unexecuted. */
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

/* The three class-2 arguments, in initialized memory. */
static const u32 class2_args[DQ_C2_ARGS] = { 32u, 37u, 0xFFFFFFFFu };

/* Class 3's argument, and class 4's repeated one. */
#define C3_ARG 0u
#define C4_REPEAT_ARG 7u

/* The completed-flip bit class 3 leaves in the word. */
#define FLIP_DONE 0x80000000u

int main(void)
{
    sys_mem_addr_t host = 0;
    struct dq_page_attr pa __attribute__((aligned(8)));
    volatile u32 *pa_words = (volatile u32 *)&pa;
    u32 orig[DQ_HEADS];
    u32 *label0;
    s32 rc;
    unsigned int h, i, writable, stop = 0;

    result[W_TIMEOUT_HEAD] = NO_METHOD;
    result[W_TIMEOUT_ARG] = NO_METHOD;
    result[W_TIMEOUT_METHOD] = NO_METHOD;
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
     * process, so the area is not freed here; process exit releases both
     * it and the context, and the test creates no other kernel object. */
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
        writable = 0;
        result[W_SKIP_REASON] = 1;
        note_fail(4);
    } else if ((pa.attribute & SYS_MEMORY_PROT_READ_WRITE) == 0) {
        writable = 0;
        result[W_SKIP_REASON] = 2;
    } else {
        writable = 1;
        result[W_SKIP_REASON] = 0;
    }
    result[W_WRITABLE] = writable;
    /* Classes 1, 2 and 3 each need a PPU store. */
    result[W_SKIPPED] = writable ? 0u : 7u;

    /* Before any method. */
    snapshot(W_START_SNAP);
    for (h = 0; h < DQ_HEADS; h++)
        orig[h] = *head_flag(h);

    for (h = 0; h < DQ_HEADS && !stop; h++) {
        volatile unsigned int *flag = head_flag(h);

        if (writable) {
            /* Class 1: every bit index, each into a cleared word. */
            for (i = 0; i < DQ_C1_ARGS; i++) {
                *flag = 0;
                if (send_method(DQ_METHOD(h, DQ_C1_FIRST + i), h, i)) {
                    stop = 1;
                    break;
                }
            }
            /* Class 2: arguments above the bit-index range. */
            for (i = 0; i < DQ_C2_ARGS && !stop; i++) {
                *flag = 0;
                if (send_method(DQ_METHOD(h, DQ_C2_FIRST + i), h, class2_args[i]))
                    stop = 1;
            }
            /* Class 3: into a word holding only the completed-flip bit. */
            if (!stop) {
                *flag = FLIP_DONE;
                if (send_method(DQ_METHOD(h, DQ_C3_FIRST), h, C3_ARG))
                    stop = 1;
            }
        }

        /* Class 4: every argument in turn with no clear between them,
         * then one argument a second time. */
        for (i = 0; i < DQ_C1_ARGS && !stop; i++) {
            if (send_method(DQ_METHOD(h, DQ_C4_FIRST + i), h, i))
                stop = 1;
        }
        if (!stop) {
            if (send_method(DQ_METHOD(h, DQ_C4_FIRST + DQ_C1_ARGS), h, C4_REPEAT_ARG))
                stop = 1;
        }

        /* Class 5: the neighbours and the other heads, after this head's
         * methods. */
        snapshot(W_CLASS5_SNAP(h));
        if (!stop)
            result[W_HEADS_DONE] = h + 1;
    }

    if (writable) {
        for (h = 0; h < DQ_HEADS; h++)
            *head_flag(h) = orig[h];
        result[W_RESTORED] = 1;
    } else {
        result[W_RESTORED] = 0;
    }
    snapshot(W_END_SNAP);

    drain();

    cgov_write_frame(result, DQ_FRAME_BYTES);
    return 0;
}
