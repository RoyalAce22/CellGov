/* PPU program: what an RSX driver-queue method does to a PPU reservation
 * on its head's flag word in the driver-info block.
 *
 * It brings an RSX context up through libgcm as rsx_driver_queue_flags
 * does, and writes command words by hand: the driver-queue method
 * 0xE940 + 4 * h for head slot h, and the channel's set reference behind
 * it, which the program polls to tell that the channel went past the
 * method. No semaphore method, no semaphore DMA object and no flip: see
 * tests/micro/console_crashes.md.
 *
 * Before each stage the program rewrites the result file with the
 * stage's number, so a run that stops inside a stage leaves that number.
 *
 *   1  plain      lwarx and stwcx. on a word of the program's own data
 *   2  lone       lwarx on head 0's flag word in a child thread, nothing
 *                 after it. The main thread records whether the child
 *                 passed the instruction and whether the thread still
 *                 exists. The later stages run only when it passed.
 *   3  control    lwarx and stwcx. on head 0's flag word, no method
 *   4  same word  lwarx on head 0's flag word, method head 0 with bit
 *                 argument 5, a poll of the set reference, then stwcx.
 *                 on head 0's flag word
 *   5  other line lwarx on head 0's flag word, method head 2 with bit
 *                 argument 7, the same poll, then stwcx. on head 0's
 *                 word. Head 2's word is 128 bytes above head 0's.
 *
 * Every driver-info address comes from label 0: the block starts
 * 0x100000 bytes below gcmGetLabelAddress(0). Each stage clears the two
 * flag words with plain stores first. A stwcx. that stores leaves the
 * guest value in the word. A stage that did not run holds SKIP.
 *
 * Output layout (TTY payload = CGOV magic + 60 bytes, 15 big-endian
 * words):
 *    0  status        0 = the run ended; 0x8000 = a progress record
 *                     (the run stopped inside the stage in word 1);
 *                     0x100 = the host allocation failed, 0x80 = rsxInit
 *                     failed (word 1 holds its error), 0x20 = the child
 *                     thread could not be made (word 1 holds the return
 *                     code), 0x1 = the set reference never arrived (word
 *                     1 holds the stage)
 *    1  detail        the stage a progress record or a failure names,
 *                     else 0
 *    2  the low byte of head 0's flag word address
 *    3  plain: 1 when the stwcx. stored
 *    4  plain: the word afterwards
 *    5  lone: 1 when the child reached the lwarx
 *    6  lone: 1 when the child passed the lwarx
 *    7  lone: the get-priority answer for the child after the wait: 0
 *       while the thread exists
 *    8  control: 1 when the stwcx. stored
 *    9  control: head 0's word afterwards
 *   10  same word: 1 when the stwcx. stored
 *   11  same word: head 0's word afterwards
 *   12  other line: 1 when the stwcx. stored
 *   13  other line: head 0's word afterwards
 *   14  other line: head 2's word afterwards
 */

#include <string.h>

#include <sys/memory.h>
#include <sys/process.h>
#include <sys/tty.h>
#include <rsx/gcm_sys.h>
#include <rsx/rsx.h>

#include "cgov_out.h"
#include "cgov_lv2.h"
#include "cgov_ppu.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define HOST_SIZE  (1024 * 1024)
#define CMD_SIZE   0x20000
#define MAX_POLLS  1000000u

/* The driver-info block starts one MiB below label 0's address. Head slot
 * h's flag word is at 0x10c0 + 0x40 * h. */
#define DI_BELOW_LABEL0 0x100000u
#define DI_HEAD_FLAGS   0x10C0u
#define DI_HEAD_STRIDE  0x0040u

/* The driver methods 0xe940 + 4 * h and the channel's set reference. A
 * method header is count << 18 | method. */
#define GCM_DRIVER_QUEUE 0xE940u
#define SET_REF          0x0050u
#define COUNT_SHIFT      18
#define FIRST_REF        0x200u

#define GUEST 0x600D0001u
#define SKIP  0x5C1F5C1Fu

#define THREAD_JOINABLE 1
#define CHILD_EXIT  0xE5
#define CHILD_PRIO  1000
#define STACK_SIZE  0x4000
#define BEFORE_TICKS 80000000ull  /* about one second of time base */
#define AFTER_TICKS  160000000ull /* about two seconds */

#define STATUS_ALLOC_FAILED  0x100u
#define STATUS_INIT_FAILED   0x80u
#define STATUS_NO_THREAD     0x20u
#define STATUS_NOT_RELEASED  0x1u
#define STATUS_PROGRESS      0x8000u

struct TestResult {
    unsigned int status;
    unsigned int detail;
    unsigned int low_head0;
    unsigned int plain_stored;
    unsigned int plain_word;
    unsigned int lone_before;
    unsigned int lone_after;
    unsigned int lone_thread;
    unsigned int control_stored;
    unsigned int control_word;
    unsigned int same_stored;
    unsigned int same_word;
    unsigned int other_stored;
    unsigned int other_word0;
    unsigned int other_word2;
};

static struct TestResult result;
static gcmContextData *context;
static gcmControlRegister *control;
static volatile unsigned char *dinfo;
static volatile unsigned int plain_line[64] __attribute__((aligned(128)));
static volatile unsigned int before;
static volatile unsigned int after;
static volatile unsigned int *lone_target;
static unsigned int ref_next = FIRST_REF;

/* lwarx on the word, discarding the value. */
static inline void reserve(volatile unsigned int *p)
{
    unsigned int v;
    __asm__ volatile("lwarx %0,0,%1" : "=r"(v) : "r"(p) : "memory");
}

/* stwcx. of `value`; 1 when CR0.EQ says the store happened. */
static inline unsigned int store_conditional(volatile unsigned int *p,
                                             unsigned int value)
{
    unsigned int cr;
    __asm__ volatile("stwcx. %2,0,%1\n\tmfcr %0"
                     : "=r"(cr)
                     : "r"(p), "r"(value)
                     : "cr0", "memory");
    return (cr >> 29) & 1u;
}

static volatile unsigned int *head_flag(unsigned int h)
{
    return (volatile unsigned int *)(dinfo + DI_HEAD_FLAGS + DI_HEAD_STRIDE * h);
}

/* Sends head `h`'s driver-queue method with `arg` and a set reference of
 * a fresh value, flushes, and polls the reference with plain loads.
 * Returns 1 when the reference arrived. */
static int send_method(unsigned int h, u32 arg)
{
    u32 want = ref_next++;
    unsigned int i;

    *context->current++ = (1u << COUNT_SHIFT) | (GCM_DRIVER_QUEUE + 4u * h);
    *context->current++ = arg;
    *context->current++ = (1u << COUNT_SHIFT) | SET_REF;
    *context->current++ = want;
    rsxFlushBuffer(context);
    for (i = 0; i < MAX_POLLS; i++) {
        if (control->ref == want)
            return 1;
    }
    return 0;
}

/* Rewrites the result file with the stage the run has reached. Called
 * only outside a reservation: the write is a system call. */
static void progress(unsigned int stage)
{
    unsigned int status = result.status;

    result.status = STATUS_PROGRESS;
    result.detail = stage;
    cgov_write_frame(&result, sizeof(result));
    result.status = status;
    result.detail = 0;
}

static int fail_frame(unsigned int status, unsigned int detail)
{
    result.status |= status;
    result.detail = detail;
    cgov_write_frame(&result, sizeof(result));
    return (int)result.status;
}

/* The toolchain's &fn is a 24-byte ELFv1 descriptor; syscall 52's
 * thread-init block names an 8-byte { u32 code; u32 toc } one. */
struct thread_param {
    unsigned int entry_opd_ptr;
    unsigned int tls;
    unsigned int opd_code;
    unsigned int opd_toc;
};

static u64 make_param(struct thread_param *p, const void *fn)
{
    const struct elfv1_opd *desc = (const struct elfv1_opd *)fn;
    p->opd_code = (unsigned int)desc->code;
    p->opd_toc = (unsigned int)desc->toc;
    p->entry_opd_ptr = (unsigned int)(unsigned long)&p->opd_code;
    p->tls = self_tls();
    return (u64)(unsigned long)p;
}

static unsigned int wait_flag(volatile unsigned int *flag, unsigned long long ticks)
{
    unsigned long long t0 = timebase();
    while (timebase() - t0 < ticks) {
        if (*flag)
            return 1;
    }
    return *flag ? 1 : 0;
}

static void child(u64 arg)
{
    (void)arg;
    before = 1;
    __sync_synchronize();
    reserve(lone_target);
    __sync_synchronize();
    after = 1;
    __sync_synchronize();
    syscall1_noreturn(SYS_PPU_THREAD_EXIT, CHILD_EXIT);
    for (;;) { }
}

static struct thread_param param __attribute__((aligned(8)));
static unsigned long long tid;
static unsigned long long exit_value;
static int prio;

/* Stage 2. Returns 0 when the thread could not be made or started, with
 * the failing return code in `*rc`. */
static int run_lone(volatile unsigned int *word, unsigned int *rc)
{
    lone_target = word;
    before = after = 0;
    *rc = (unsigned int)syscall8_s32(SYS_PPU_THREAD_CREATE, (u64)(unsigned long)&tid,
                                     make_param(&param, (const void *)&child), 0, 0,
                                     CHILD_PRIO, STACK_SIZE, THREAD_JOINABLE, 0);
    if (*rc != 0)
        return 0;
    *rc = (unsigned int)syscall2_s32(SYS_PPU_THREAD_START, tid, 0);
    if (*rc != 0)
        return 0;
    result.lone_before = wait_flag(&before, BEFORE_TICKS);
    result.lone_after = wait_flag(&after, AFTER_TICKS);
    result.lone_thread = (unsigned int)syscall2_s32(SYS_PPU_THREAD_GET_PRIORITY, tid,
                                                    (u64)(unsigned long)&prio);
    if (result.lone_after) {
        exit_value = 0xFFFFFFFFFFFFFFFFull;
        syscall2_s32(SYS_PPU_THREAD_JOIN, tid, (u64)(unsigned long)&exit_value);
    }
    return 1;
}

int main(void)
{
    sys_mem_addr_t host = 0;
    volatile unsigned int *word0;
    volatile unsigned int *word2;
    unsigned int rc;
    unsigned int *skipped;
    s32 init;

    if (sysMemoryAllocate(HOST_SIZE, SYS_MEMORY_PAGE_SIZE_1M, &host) != 0)
        return fail_frame(STATUS_ALLOC_FAILED, 0);
    init = rsxInit(&context, CMD_SIZE, HOST_SIZE, (void *)(unsigned long)host);
    if (init != 0)
        return fail_frame(STATUS_INIT_FAILED, (unsigned int)init);
    control = gcmGetControlRegister();
    dinfo = (volatile unsigned char *)((unsigned long)gcmGetLabelAddress(0) - DI_BELOW_LABEL0);
    word0 = head_flag(0);
    word2 = head_flag(2);
    result.low_head0 = (unsigned int)(unsigned long)word0 & 0xffu;
    for (skipped = &result.control_stored; skipped <= &result.other_word2; skipped++)
        *skipped = SKIP;

    progress(1);
    plain_line[0] = 0;
    reserve(&plain_line[0]);
    result.plain_stored = store_conditional(&plain_line[0], GUEST);
    result.plain_word = plain_line[0];

    progress(2);
    *word0 = 0;
    *word2 = 0;
    if (!run_lone(word0, &rc))
        return fail_frame(STATUS_NO_THREAD, rc);
    if (!result.lone_after) {
        cgov_write_frame(&result, sizeof(result));
        return 0;
    }

    progress(3);
    *word0 = 0;
    *word2 = 0;
    reserve(word0);
    result.control_stored = store_conditional(word0, GUEST);
    result.control_word = *word0;

    progress(4);
    *word0 = 0;
    *word2 = 0;
    reserve(word0);
    if (!send_method(0, 5))
        return fail_frame(STATUS_NOT_RELEASED, 4);
    result.same_stored = store_conditional(word0, GUEST);
    result.same_word = *word0;

    progress(5);
    *word0 = 0;
    *word2 = 0;
    reserve(word0);
    if (!send_method(2, 7))
        return fail_frame(STATUS_NOT_RELEASED, 5);
    result.other_stored = store_conditional(word0, GUEST);
    result.other_word0 = *word0;
    result.other_word2 = *word2;

    cgov_write_frame(&result, sizeof(result));
    return 0;
}
