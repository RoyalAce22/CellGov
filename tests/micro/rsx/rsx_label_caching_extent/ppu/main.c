/* PPU program: how far the caching-inhibited storage of a game
 * process's RSX reports block reaches.
 *
 * The PPE takes the alignment interrupt for a load whose operand is not
 * aligned only in caching-inhibited storage; in cacheable storage the
 * load completes. The reports block starts at label 0's address, and
 * the driver-info block ends there: it starts 0x100000 bytes below, as
 * rsx_driver_queue_reservation reads it. Each stage runs one load in a
 * child thread, nothing after it, while the main thread records whether
 * the child passed the load and whether the thread still exists
 * afterwards. L0 is label 0's address. The stages come in pairs, an
 * aligned lwz that completes in either kind of storage (it shows the
 * place is mapped) and an lwz one byte past a word boundary:
 *
 *   1,2  driver-info start    aligned lwz at L0 - 0x100000, then lwz at
 *                             that address + 1
 *   3,4  driver-info end      aligned lwz at L0 - 4, then lwz at
 *                             L0 - 5
 *   5,6  reports start        aligned lwz at L0, then lwz at L0 + 1
 *   7,8  reports end          aligned lwz at L0 + 0x100000 - 4, then
 *                             lwz at L0 + 0x100000 - 7
 *
 * It brings an RSX context up through libgcm as rsx_label_write_poll
 * does, and sends no RSX method after that. It writes nothing to either
 * block. Before each stage it rewrites the result file with the stage's
 * number, so a run that stops inside a stage leaves that number.
 *
 * Output layout (TTY payload = CGOV magic + 108 bytes, 27 big-endian
 * words):
 *    0  status        0 = the run ended; 0x8000 = a progress record
 *                     (the run stopped inside the stage in word 1);
 *                     0x100 = the host allocation failed, 0x80 = rsxInit
 *                     failed (word 1 holds its error), 0x40 = no label
 *                     address, 0x20 = a child thread could not be made
 *                     or started (word 1 holds the stage, word 2 the
 *                     failing call's return code)
 *    1  detail        the stage a progress record or a failure names,
 *                     else 0
 *    2  the low byte of label 0's address; or the return code a failed
 *       thread call gave
 *  3 + 3 * (stage - 1), for each stage 1 to 8:
 *       +0  1 when the child reached the access
 *       +1  1 when the child passed the access
 *       +2  the get-priority answer for the child after the wait: 0
 *           while the thread exists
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
#define STATUS_PROGRESS      0x8000u

#define STAGES 8

struct stage_result {
    unsigned int before;
    unsigned int after;
    unsigned int thread;
};

struct TestResult {
    unsigned int status;
    unsigned int detail;
    unsigned int low_l0;
    struct stage_result stage[STAGES];
};

static struct TestResult result;
static gcmContextData *context;
static volatile unsigned int before;
static volatile unsigned int after;
static volatile unsigned long target;

/* lwz from `addr`, discarding the value. */
static inline void load_word(unsigned long addr)
{
    unsigned int v;
    __asm__ volatile("lwz %0,0(%1)" : "=r"(v) : "b"(addr) : "memory");
}

/* Rewrites the result file with the stage the run has reached. */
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
static int prio;

/* Runs the load in a child thread and fills `out`. Returns 0 when the
 * thread could not be made or started, with the failing return code in
 * `*rc`. */
static int run_stage(unsigned long addr, struct stage_result *out, unsigned int *rc)
{
    target = addr;
    before = after = 0;
    __sync_synchronize();
    *rc = (unsigned int)syscall8_s32(SYS_PPU_THREAD_CREATE, (u64)(unsigned long)&tid,
                                     make_param(&param, (const void *)&child), 0, 0,
                                     CHILD_PRIO, STACK_SIZE, THREAD_JOINABLE, 0);
    if (*rc != 0)
        return 0;
    *rc = (unsigned int)syscall2_s32(SYS_PPU_THREAD_START, tid, 0);
    if (*rc != 0)
        return 0;
    out->before = wait_flag(&before, BEFORE_TICKS);
    out->after = wait_flag(&after, AFTER_TICKS);
    out->thread = (unsigned int)syscall2_s32(SYS_PPU_THREAD_GET_PRIORITY, tid,
                                             (u64)(unsigned long)&prio);
    if (out->after) {
        exit_value = 0xFFFFFFFFFFFFFFFFull;
        syscall2_s32(SYS_PPU_THREAD_JOIN, tid, (u64)(unsigned long)&exit_value);
    }
    return 1;
}

int main(void)
{
    sys_mem_addr_t host = 0;
    unsigned long l0;
    unsigned long addrs[STAGES];
    unsigned int rc;
    unsigned int i;
    s32 init;

    if (sysMemoryAllocate(HOST_SIZE, SYS_MEMORY_PAGE_SIZE_1M, &host) != 0)
        return fail_frame(STATUS_ALLOC_FAILED, 0);
    init = rsxInit(&context, CMD_SIZE, HOST_SIZE, (void *)(unsigned long)host);
    if (init != 0)
        return fail_frame(STATUS_INIT_FAILED, (unsigned int)init);
    l0 = (unsigned long)gcmGetLabelAddress(0);
    if (l0 == 0)
        return fail_frame(STATUS_NO_LABEL, 0);
    result.low_l0 = (unsigned int)l0 & 0xffu;
    addrs[0] = l0 - BLOCK_SIZE;
    addrs[1] = l0 - BLOCK_SIZE + 1;
    addrs[2] = l0 - 4;
    addrs[3] = l0 - 5;
    addrs[4] = l0;
    addrs[5] = l0 + 1;
    addrs[6] = l0 + BLOCK_SIZE - 4;
    addrs[7] = l0 + BLOCK_SIZE - 7;

    for (i = 0; i < STAGES; i++) {
        progress(i + 1);
        if (!run_stage(addrs[i], &result.stage[i], &rc)) {
            result.low_l0 = rc;
            return fail_frame(STATUS_NO_THREAD, i + 1);
        }
    }

    cgov_write_frame(&result, sizeof(result));
    return 0;
}
