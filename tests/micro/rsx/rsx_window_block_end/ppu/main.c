/* PPU program: where the console's backing of each RSX window block ends.
 *
 * The driver-info block starts 0x100000 bytes below label 0's address
 * L0, and the reports block starts at L0, as rsx_label_caching_extent
 * reads them. That capture shows an aligned lwz completing at each
 * block's first word and faulting at its last word (start + 0x100000 -
 * 4). This program bisects between the two, one block after the other:
 * the driver-info block first, then the reports block. Each step runs
 * one aligned lwz in a child thread, nothing after it, and the main
 * thread records whether the child passed the load. An aligned lwz
 * completes in either kind of storage, so a step that does not pass
 * names an offset the console does not back. The bisection keeps `lo`
 * at an offset that passed and `hi` at one that did not, until the two
 * are one word apart.
 *
 * For each block it then runs an aligned lwz at the first word of each
 * 4 KB page below `hi` (at most PAGE_CHECKS pages, evenly spread), to
 * show that the backing below the end has no hole.
 *
 * It brings an RSX context up through libgcm as rsx_label_write_poll
 * does, and sends no RSX method after that. It writes nothing to either
 * block. Before each step it rewrites the result file with the step's
 * number, so a run that stops inside a step leaves that number.
 *
 * Output layout (TTY payload = CGOV magic + 4 * 99 bytes, 99 big-endian
 * words):
 *    0  status        0 = the run ended; 0x8000 = a progress record
 *                     (the run stopped inside the step in word 1);
 *                     0x100 = the host allocation failed, 0x80 = rsxInit
 *                     failed (word 1 holds its error), 0x40 = no label
 *                     address, 0x20 = a child thread could not be made
 *                     or started (word 1 holds the step, word 2 the
 *                     failing call's return code), 0x10 = a block's
 *                     first word did not pass or its last word passed
 *                     (word 1 holds the step)
 *    1  detail        the step a progress record or a failure names,
 *                     else 0
 *    2  the low byte of label 0's address; or the return code a failed
 *       thread call gave
 *  3 + 48 * block, for block 0 (driver info) and block 1 (reports):
 *       +0  lo         the highest offset whose aligned lwz passed
 *       +1  hi         the lowest offset above lo whose aligned lwz did
 *                      not pass; hi - lo is 4 when the bisection ended
 *       +2  bisection steps run, at most MAX_STEPS
 *       +3  page checks run
 *       +4  page checks that did not pass
 *       +5  the offset of the first page check that did not pass, or
 *           0xFFFFFFFF
 *       +6 + 2 * i, for each bisection step i below MAX_STEPS:
 *           +0  the offset the step loaded, or 0x5C1F5C1F
 *           +1  1 when the child passed the load, 0 when not, or
 *               0x5C1F5C1F for a step that did not run
 */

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
#define CMD_SIZE   0x10000

#define BLOCK_SIZE 0x100000ul
#define PAGE_SIZE  0x1000ul
#define BLOCKS     2

#define THREAD_JOINABLE 1
#define CHILD_EXIT  0xE5
#define CHILD_PRIO  1000
#define STACK_SIZE  0x4000
#define BEFORE_TICKS 80000000ull  /* about one second of time base */
#define AFTER_TICKS  40000000ull  /* about half a second */

#define STATUS_ALLOC_FAILED  0x100u
#define STATUS_INIT_FAILED   0x80u
#define STATUS_NO_LABEL      0x40u
#define STATUS_NO_THREAD     0x20u
#define STATUS_BAD_ENDS      0x10u
#define STATUS_PROGRESS      0x8000u

#define MAX_STEPS   21
#define PAGE_CHECKS 64
#define SKIP        0x5C1F5C1Fu
#define NO_HOLE     0xFFFFFFFFu

struct step_record {
    unsigned int offset;
    unsigned int passed;
};

struct block_result {
    unsigned int lo;
    unsigned int hi;
    unsigned int steps;
    unsigned int pages;
    unsigned int holes;
    unsigned int first_hole;
    struct step_record step[MAX_STEPS];
};

struct TestResult {
    unsigned int status;
    unsigned int detail;
    unsigned int low_l0;
    struct block_result block[BLOCKS];
};

static struct TestResult result;
static gcmContextData *context;
static volatile unsigned int before;
static volatile unsigned int after;
static volatile unsigned long target;
static unsigned int step_number;

/* lwz from `addr`, discarding the value. */
static inline void load_word(unsigned long addr)
{
    unsigned int v;
    __asm__ volatile("lwz %0,0(%1)" : "=r"(v) : "b"(addr) : "memory");
}

/* Rewrites the result file with the step the run has reached. */
static void progress(unsigned int step)
{
    unsigned int status = result.status;

    result.status = STATUS_PROGRESS;
    result.detail = step;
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
    load_word(target);
    __sync_synchronize();
    after = 1;
    __sync_synchronize();
    syscall1_noreturn(SYS_PPU_THREAD_EXIT, CHILD_EXIT);
    for (;;) { }
}

static struct thread_param param __attribute__((aligned(8)));
static unsigned long long tid;
static unsigned long long exit_value;
static unsigned int thread_rc;

/* Runs one aligned lwz at `addr` in a child thread. Returns 1 when the
 * child passed it, 0 when not, and -1 when the thread could not be made
 * or started, with the failing return code in `thread_rc`. */
static int passes(unsigned long addr)
{
    unsigned int passed;

    step_number++;
    progress(step_number);
    target = addr;
    before = after = 0;
    __sync_synchronize();
    thread_rc = (unsigned int)syscall8_s32(SYS_PPU_THREAD_CREATE, (u64)(unsigned long)&tid,
                                           make_param(&param, (const void *)&child), 0, 0,
                                           CHILD_PRIO, STACK_SIZE, THREAD_JOINABLE, 0);
    if (thread_rc != 0)
        return -1;
    thread_rc = (unsigned int)syscall2_s32(SYS_PPU_THREAD_START, tid, 0);
    if (thread_rc != 0)
        return -1;
    (void)wait_flag(&before, BEFORE_TICKS);
    passed = wait_flag(&after, AFTER_TICKS);
    if (passed) {
        exit_value = 0xFFFFFFFFFFFFFFFFull;
        syscall2_s32(SYS_PPU_THREAD_JOIN, tid, (u64)(unsigned long)&exit_value);
    }
    return (int)passed;
}

/* Bisects the end of the block at `base` into `out`. Returns 0, or the
 * failing status. */
static unsigned int probe_block(unsigned long base, struct block_result *out)
{
    unsigned int lo = 0;
    unsigned int hi = (unsigned int)(BLOCK_SIZE - 4);
    unsigned int i;
    unsigned int pages;
    unsigned int stride;
    int p;

    p = passes(base + lo);
    if (p < 0)
        return STATUS_NO_THREAD;
    if (p == 0)
        return STATUS_BAD_ENDS;
    p = passes(base + hi);
    if (p < 0)
        return STATUS_NO_THREAD;
    if (p == 1)
        return STATUS_BAD_ENDS;

    for (i = 0; i < MAX_STEPS && hi - lo > 4; i++) {
        unsigned int mid = ((lo + hi) / 2) & ~3u;

        p = passes(base + mid);
        if (p < 0)
            return STATUS_NO_THREAD;
        out->step[i].offset = mid;
        out->step[i].passed = (unsigned int)p;
        if (p)
            lo = mid;
        else
            hi = mid;
        out->steps = i + 1;
    }
    out->lo = lo;
    out->hi = hi;

    pages = (unsigned int)((hi + PAGE_SIZE - 1) / PAGE_SIZE);
    stride = 1;
    while (pages / stride > PAGE_CHECKS)
        stride++;
    for (i = 0; i < pages; i += stride) {
        unsigned int offset = i * (unsigned int)PAGE_SIZE;

        p = passes(base + offset);
        if (p < 0)
            return STATUS_NO_THREAD;
        out->pages++;
        if (!p) {
            out->holes++;
            if (out->first_hole == NO_HOLE)
                out->first_hole = offset;
        }
    }
    return 0;
}

int main(void)
{
    sys_mem_addr_t host = 0;
    unsigned long l0;
    unsigned int b;
    unsigned int i;
    unsigned int status;
    s32 init;

    for (b = 0; b < BLOCKS; b++) {
        result.block[b].first_hole = NO_HOLE;
        for (i = 0; i < MAX_STEPS; i++) {
            result.block[b].step[i].offset = SKIP;
            result.block[b].step[i].passed = SKIP;
        }
    }
    if (sysMemoryAllocate(HOST_SIZE, SYS_MEMORY_PAGE_SIZE_1M, &host) != 0)
        return fail_frame(STATUS_ALLOC_FAILED, 0);
    init = rsxInit(&context, CMD_SIZE, HOST_SIZE, (void *)(unsigned long)host);
    if (init != 0)
        return fail_frame(STATUS_INIT_FAILED, (unsigned int)init);
    l0 = (unsigned long)gcmGetLabelAddress(0);
    if (l0 == 0)
        return fail_frame(STATUS_NO_LABEL, 0);
    result.low_l0 = (unsigned int)l0 & 0xffu;

    for (b = 0; b < BLOCKS; b++) {
        unsigned long base = b == 0 ? l0 - BLOCK_SIZE : l0;

        status = probe_block(base, &result.block[b]);
        if (status == STATUS_NO_THREAD)
            result.low_l0 = thread_rc;
        if (status != 0)
            return fail_frame(status, step_number);
    }

    cgov_write_frame(&result, sizeof(result));
    return 0;
}
