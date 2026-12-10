/* PPU program: what an RSX label write does to a PPU reservation.
 *
 * It brings an RSX context up through libgcm as rsx_label_write_poll
 * does, and then runs these stages in order. Before each stage it
 * rewrites the result file with the stage's number, so a run that stops
 * inside a stage leaves that number.
 *
 *   1  plain      lwarx and stwcx. on a word of the program's own data,
 *                 as the reference for what the pair does at all
 *   2  lone       lwarx on label A's word in a child thread, nothing
 *                 after it. The main thread records whether the child
 *                 passed the instruction and whether the thread still
 *                 exists. The later stages run only when it passed.
 *   3  control    lwarx and stwcx. on label A's word, no RSX write
 *   4  same word  lwarx on A, the RSX writes label A itself, a poll with
 *                 plain loads, then stwcx. on A
 *   5  same line  as 4, with the RSX writing label B, the next 16-byte
 *                 label: the same 128-byte line as A when the label base
 *                 is 128-byte aligned (words 2 to 4 record the low byte
 *                 of each label's address, so the frame says whether it
 *                 is)
 *   6  other line as 4, with the RSX writing label C, 128 bytes above A:
 *                 a different line
 *
 * A stwcx. that stores leaves the guest value in the word. One that does
 * not leaves it as it was: the RSX's value for a write to the word, zero
 * otherwise. A stage that did not run holds SKIP.
 *
 * Nothing here sends a semaphore DMA select, a flip or an acquire: only
 * the offset and release pair that rsx_label_write_poll sent. See
 * tests/micro/console_crashes.md.
 *
 * Output layout (TTY payload = CGOV magic + 80 bytes, 20 big-endian
 * words):
 *    0  status        0 = the run ended; 0x8000 = a progress record
 *                     (the run stopped inside the stage in word 1);
 *                     0x100 = the host allocation failed, 0x80 = rsxInit
 *                     failed (word 1 holds its error), 0x40 = no label
 *                     address, 0x20 = the child thread could not be made
 *                     (word 1 holds the failing call's return code),
 *                     0x1 = a release never showed (word 1 holds the
 *                     stage)
 *    1  detail        the stage a progress record or a failure names,
 *                     else 0
 *    2  the low byte of label A's address, label 64's
 *    3  the low byte of label B's address, label 65's
 *    4  the low byte of label C's address, label 72's
 *    5  plain: 1 when the stwcx. stored, 0 when it did not
 *    6  plain: the word afterwards
 *    7  lone: 1 when the child reached the lwarx
 *    8  lone: 1 when the child passed the lwarx
 *    9  lone: the get-priority answer for the child after the wait: 0
 *       while the thread exists
 *   10  control: 1 when the stwcx. stored
 *   11  control: A afterwards
 *   12  same word: 1 when the stwcx. stored
 *   13  same word: A afterwards
 *   14  same line: 1 when the stwcx. stored
 *   15  same line: A afterwards
 *   16  same line: B afterwards
 *   17  other line: 1 when the stwcx. stored
 *   18  other line: A afterwards
 *   19  other line: C afterwards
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

#define LABEL_A 64
#define LABEL_B 65
#define LABEL_C 72

#define GUEST      0x600D0001u
#define RSX_VALUE  0xCAFE0000u
#define SKIP       0x5C1F5C1Fu
#define HOST_SIZE  (1024 * 1024)
#define CMD_SIZE   0x10000
#define MAX_POLLS  1000000u

#define THREAD_JOINABLE 1
#define CHILD_EXIT  0xE5
#define CHILD_PRIO  1000
#define STACK_SIZE  0x4000
#define BEFORE_TICKS 80000000ull  /* about one second of time base */
#define AFTER_TICKS  160000000ull /* about two seconds */

#define STATUS_ALLOC_FAILED  0x100u
#define STATUS_INIT_FAILED   0x80u
#define STATUS_NO_LABEL      0x40u
#define STATUS_NO_THREAD     0x20u
#define STATUS_NOT_RELEASED  0x1u
#define STATUS_PROGRESS      0x8000u

struct TestResult {
    unsigned int status;
    unsigned int detail;
    unsigned int low_a;
    unsigned int low_b;
    unsigned int low_c;
    unsigned int plain_stored;
    unsigned int plain_word;
    unsigned int lone_before;
    unsigned int lone_after;
    unsigned int lone_thread;
    unsigned int control_stored;
    unsigned int control_a;
    unsigned int word_stored;
    unsigned int word_a;
    unsigned int line_stored;
    unsigned int line_a;
    unsigned int line_b;
    unsigned int other_stored;
    unsigned int other_a;
    unsigned int other_c;
};

static struct TestResult result;
static gcmContextData *context;
static volatile unsigned int plain_line[64] __attribute__((aligned(128)));
static volatile unsigned int before;
static volatile unsigned int after;
static volatile unsigned int *lone_target;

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

/* Has the RSX release `value` into `index`'s label, and wait for it with
 * plain loads. Returns 1 when the label showed the value. */
static int release_and_wait(volatile unsigned int *label, unsigned char index,
                            unsigned int value)
{
    unsigned int i;

    rsxSetWriteCommandLabel(context, index, value);
    rsxFlushBuffer(context);
    for (i = 0; i < MAX_POLLS; i++) {
        if (*label == value)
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

/* Zeroes the three labels. */
static void clear_labels(volatile unsigned int *a, volatile unsigned int *b,
                         volatile unsigned int *c)
{
    *a = 0;
    *b = 0;
    *c = 0;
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
static int run_lone(volatile unsigned int *a, unsigned int *rc)
{
    lone_target = a;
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
    volatile unsigned int *a;
    volatile unsigned int *b;
    volatile unsigned int *c;
    unsigned int rc;
    s32 init;
    unsigned int *skipped;

    if (sysMemoryAllocate(HOST_SIZE, SYS_MEMORY_PAGE_SIZE_1M, &host) != 0)
        return fail_frame(STATUS_ALLOC_FAILED, 0);
    init = rsxInit(&context, CMD_SIZE, HOST_SIZE, (void *)(unsigned long)host);
    if (init != 0)
        return fail_frame(STATUS_INIT_FAILED, (unsigned int)init);
    a = gcmGetLabelAddress(LABEL_A);
    b = gcmGetLabelAddress(LABEL_B);
    c = gcmGetLabelAddress(LABEL_C);
    if (a == 0 || b == 0 || c == 0)
        return fail_frame(STATUS_NO_LABEL, 0);
    result.low_a = (unsigned int)(unsigned long)a & 0xffu;
    result.low_b = (unsigned int)(unsigned long)b & 0xffu;
    result.low_c = (unsigned int)(unsigned long)c & 0xffu;
    for (skipped = &result.control_stored; skipped <= &result.other_c; skipped++)
        *skipped = SKIP;

    progress(1);
    plain_line[0] = 0;
    reserve(&plain_line[0]);
    result.plain_stored = store_conditional(&plain_line[0], GUEST);
    result.plain_word = plain_line[0];

    progress(2);
    clear_labels(a, b, c);
    if (!run_lone(a, &rc))
        return fail_frame(STATUS_NO_THREAD, rc);
    if (!result.lone_after) {
        cgov_write_frame(&result, sizeof(result));
        return 0;
    }

    progress(3);
    clear_labels(a, b, c);
    reserve(a);
    result.control_stored = store_conditional(a, GUEST);
    result.control_a = *a;

    progress(4);
    clear_labels(a, b, c);
    reserve(a);
    if (!release_and_wait(a, LABEL_A, RSX_VALUE | 4u))
        return fail_frame(STATUS_NOT_RELEASED, 4);
    result.word_stored = store_conditional(a, GUEST);
    result.word_a = *a;

    progress(5);
    clear_labels(a, b, c);
    reserve(a);
    if (!release_and_wait(b, LABEL_B, RSX_VALUE | 5u))
        return fail_frame(STATUS_NOT_RELEASED, 5);
    result.line_stored = store_conditional(a, GUEST);
    result.line_a = *a;
    result.line_b = *b;

    progress(6);
    clear_labels(a, b, c);
    reserve(a);
    if (!release_and_wait(c, LABEL_C, RSX_VALUE | 6u))
        return fail_frame(STATUS_NOT_RELEASED, 6);
    result.other_stored = store_conditional(a, GUEST);
    result.other_a = *a;
    result.other_c = *c;

    cgov_write_frame(&result, sizeof(result));
    return 0;
}
