/* PPU probe: whether a floating-point or vector load or store that takes a
 * data storage, an alignment or an illegal-instruction interrupt leaves
 * MSR[FP] or MSR[VXU] on.
 *
 * Each case runs in a child thread of its own. The child runs the case's
 * USE word, if any, and then the case's FAULT word:
 *
 *   PAGE   accesses a page that holds nothing;
 *   FORM   is an update form with RA = 0, which is invalid. The access that
 *          it names, at 0 or in the empty page, would fault too;
 *   LOCAL  accesses RSX local memory + 0x44, which is caching-inhibited, as
 *          the ppu_may_trap_rsx_lfd, _stfd, _lvlx and _stvlx probes do.
 *
 * The probe reads the stopped child as the ppu_invalid_load_kept_registers
 * probe does:
 *
 *   1. Main gives its event queue to system call 944. From then on, a thread
 *      of this process that takes a fatal interrupt stops, and the kernel
 *      sends an event to the queue.
 *   2. The child faults.
 *   3. Main receives the event and reads the child's PC and saved MSR with
 *      system call 906.
 *   4. Main ends the arrangement with 945 and continues the child with 903.
 *      The child takes the same interrupt again, and the kernel removes it.
 *
 * At most one child is stopped at a time. Main sends 945 once ahead of the
 * first 944, and runs no case unless the answer is NOT_ARRANGED, which shows
 * that the kernel accepts the call. Every wait is a bounded poll. The run
 * ends at the first case whose set-up, event or tear-down fails. Main writes
 * a progress record before each step.
 *
 * The page is the one after the page that holds the program's TOC. Main asks
 * system call 351 about both pages first, and runs no case unless the first
 * is mapped and the second is not.
 *
 * Main brings up an RSX context through libgcm ahead of the first LOCAL case,
 * which maps local memory. The run ends there if that fails. The process
 * exit ends the context.
 *
 * A build with CASE_LIMIT set runs only the first CASE_LIMIT cases.
 *
 * Payload (big-endian u32 words):
 *   0   DONE ("UBIT") once main finished, PROGRESS ("PROG") before
 *   1   the step a progress record names (0 otherwise): the case times 16
 *       plus 1 the 944, 2 the create, 3 the wait for the event, 4 the
 *       register reads, 5 the 945, 6 the continue, 7 the RSX set-up
 *   2   the return code of 351 on the TOC's page
 *   3   the return code of 351 on the next page
 *   4   the queue create's return code
 *   5   the return code of the 945 sent ahead of the first 944
 *   6   the queue destroy's return code
 *   7   the cases that ran
 *   8 + 14 * c, the record of case c:
 *     +0      the USE word, 0 for none
 *     +1      the FAULT word
 *     +2      the first nonzero return code of the RSX set-up, 944, the
 *             create and 945, or 0
 *     +3      1 once the event arrived
 *     +4      1 if the stopped child's PC is the address of the FAULT word
 *     +5      the first nonzero return code of the two 906 calls, or 0
 *     +6..7   the child's saved MSR, high and low word
 *     +8      the return code of 903, SKIP if it was not sent
 *     +9      the per-thread answer of 903
 *     +10     system call 48 (get priority) on the child at the end: 0 while
 *             the thread exists
 *     +11     r9 at the FAULT word, low 32 bits
 *     +12..13 the event's first data doubleword, which names the interrupt:
 *             0x4000000 illegal instruction, 0x20000000 data storage,
 *             0x200000000 alignment
 */

#include <string.h>

#include <sys/memory.h>
#include <sys/process.h>
#include <sys/tty.h>
#include <rsx/gcm_sys.h>
#include <rsx/rsx.h>

#include "cgov_out.h"
#include "cgov_lv2.h"

SYS_PROCESS_PARAM(1001, 0x10000)

/* sys_dbg_continue_threads(entries*, count)
 * [OFW-4.93 lv2_kernel a:0x8000000000365818] */
#define DBG_CONTINUE_THREADS 903
/* sys_dbg_read_thread_register(thread*, selector*, out*)
 * [OFW-4.93 lv2_kernel a:0x8000000000365830] */
#define DBG_READ_THREAD_REGISTER 906
/* sys_dbg_initialize_ppu_exception_handler(queue id)
 * [OFW-4.93 lv2_kernel a:0x8000000000365960] */
#define DBG_INITIALIZE_PPU_EXCEPTION_HANDLER 944
/* sys_dbg_finalize_ppu_exception_handler(queue id)
 * [OFW-4.93 lv2_kernel a:0x8000000000365968] */
#define DBG_FINALIZE_PPU_EXCEPTION_HANDLER 945

/* The register classes of 906. */
#define CLASS_PC  9
#define CLASS_MSR 10
/* 906 on a thread that has not stopped yet. */
#define NOT_STOPPED 0x8001040Du
/* 945 in a process with no arrangement
 * [OFW-4.93 lv2_kernel a:0x800000000008e938-0x800000000008e950]. */
#define NOT_ARRANGED 0x8001042Bu

#define DONE     0x55424954u /* "UBIT" */
#define PROGRESS 0x50524F47u /* "PROG" */
#define SKIP     0x5C1F5C1Fu

#define THREAD_JOINABLE 1
#define CHILD_PRIO  1000
#define STACK_SIZE  0x4000
#define PAGE_SIZE   0x10000ul
#define TOC_BIAS    0x8000ul
#define EVENT_POLLS 400   /* times POLL_US: two seconds */
#define STOP_POLLS  200   /* times POLL_US: one second */
#define DRAIN_LIMIT 4     /* the kernel sends one event as 945 runs */
#define POLL_US     5000
#define SETTLE_US   50000
#define HOST_SIZE   0x100000 /* the RSX context's host memory, 1 MiB */
#define CMD_SIZE    0x10000
#define LOCAL_OFFSET 0x44

#define EA(p) ((u64)(unsigned long)(p))

#define NO_USE  0x00000000
#define FADD    0xFC21082A /* fadd f1,f1,f1 */
#define VADDUBM 0x10210800 /* vaddubm v1,v1,v1 */
#define LWZ     0x81490000 /* lwz r10,0(r9) */
#define LFD     0xC8290000 /* lfd f1,0(r9) */
#define STFD    0xD8290000 /* stfd f1,0(r9) */
#define LVX     0x7C2048CE /* lvx v1,0,r9 */
#define STVX    0x7C2049CE /* stvx v1,0,r9 */
#define LVLX    0x7C204C0E /* lvlx v1,0,r9 */
#define STVLX   0x7C204D0E /* stvlx v1,0,r9 */
#define LFSU    0xC4200000 /* lfsu f1,0(0) */
#define LFSUX   0x7C204C6E /* lfsux f1,0,r9 */
#define LFDU    0xCC200000 /* lfdu f1,0(0) */
#define LFDUX   0x7C204CEE /* lfdux f1,0,r9 */
#define STFSU   0xD4200000 /* stfsu f1,0(0) */
#define STFSUX  0x7C204D6E /* stfsux f1,0,r9 */
#define STFDU   0xDC200000 /* stfdu f1,0(0) */
#define STFDUX  0x7C204DEE /* stfdux f1,0,r9 */

enum { PAGE, FORM, LOCAL };

/* X(case, USE, FAULT, KIND). r9 holds the address in RSX local memory in a
 * LOCAL case, and the address of the empty page in the others. */
#define CASES(X) \
    X(0, NO_USE, LWZ, PAGE) \
    X(1, FADD, LWZ, PAGE) \
    X(2, VADDUBM, LWZ, PAGE) \
    X(3, NO_USE, LFD, PAGE) \
    X(4, NO_USE, STFD, PAGE) \
    X(5, NO_USE, LVX, PAGE) \
    X(6, NO_USE, STVX, PAGE) \
    X(7, FADD, LVX, PAGE) \
    X(8, VADDUBM, LFD, PAGE) \
    X(9, NO_USE, LFSU, FORM) \
    X(10, NO_USE, LFSUX, FORM) \
    X(11, NO_USE, LFDU, FORM) \
    X(12, NO_USE, LFDUX, FORM) \
    X(13, NO_USE, STFSU, FORM) \
    X(14, NO_USE, STFSUX, FORM) \
    X(15, NO_USE, STFDU, FORM) \
    X(16, NO_USE, STFDUX, FORM) \
    X(17, FADD, LFDU, FORM) \
    X(18, VADDUBM, LFDU, FORM) \
    X(19, NO_USE, LFD, LOCAL) \
    X(20, NO_USE, STFD, LOCAL) \
    X(21, NO_USE, LVLX, LOCAL) \
    X(22, NO_USE, STVLX, LOCAL)
#define CASE_COUNT 23
#ifndef CASE_LIMIT
#define CASE_LIMIT CASE_COUNT
#endif

#define HEADER_WORDS 8
#define CASE_WORDS   14
#define WORDS        (HEADER_WORDS + CASE_WORDS * CASE_COUNT)

#define STR_(x) #x
#define STR(x) STR_(x)

struct sys_event {
    unsigned long long source;
    unsigned long long data1;
    unsigned long long data2;
    unsigned long long data3;
};

/* sys_event_queue_attribute_t: protocol@0 (FIFO), type@4 (PPU queue),
 * name@8. */
static const unsigned int queue_attr[4] __attribute__((aligned(8))) = { 1, 1, 0, 0 };

/* The label on each case's FAULT word, in child(). */
#define X(c, use, fault, kind) extern const unsigned int unit_fault_##c[];
CASES(X)
#undef X

static const struct {
    unsigned int use, fault, kind;
    const unsigned int *at;
} cases[CASE_COUNT] = {
#define X(c, use, fault, kind) { use, fault, kind, unit_fault_##c },
    CASES(X)
#undef X
};

static volatile unsigned int result[WORDS] __attribute__((aligned(128)));
static struct cg_thread_param param[CASE_COUNT] __attribute__((aligned(8)));
static unsigned long long tid[CASE_COUNT];
static unsigned long hole;
static unsigned long local;
static volatile unsigned long address; /* r9 of the next child */
static gcmContextData *context;
static volatile unsigned int queue_id __attribute__((aligned(8)));
static volatile unsigned long long attribute[16] __attribute__((aligned(16)));
static struct sys_event event __attribute__((aligned(8)));
static volatile unsigned int event_count __attribute__((aligned(8)));
static unsigned int thread_ref[4] __attribute__((aligned(16)));
static unsigned int selector[2] __attribute__((aligned(8)));
static volatile unsigned long long out[2] __attribute__((aligned(16)));
static volatile unsigned int control[6] __attribute__((aligned(16)));
static int prio;

/* r2, which the link sets TOC_BIAS bytes past the start of the TOC. */
static unsigned long toc_pointer(void)
{
    unsigned long r2;
    __asm__ volatile("mr %0, 2" : "=r"(r2));
    return r2;
}

static void progress(unsigned int step)
{
    result[0] = PROGRESS;
    result[1] = step;
    CGOV_OUT_FILE_WRITE(result, sizeof(result));
}

static void put64(unsigned int at, unsigned long long v)
{
    result[at] = (unsigned int)(v >> 32);
    result[at + 1] = (unsigned int)v;
}

/* One copy only: the asm defines a label for each case. */
static void __attribute__((noinline, noclone)) child(u64 c)
{
    register unsigned long r9 __asm__("9") = address;

    switch (c) {
#define X(n, use, fault, kind) \
    case n: \
        __asm__ volatile( \
            ".if " STR(use) "\n\t" \
            ".long " STR(use) "\n\t" \
            ".endif\n" \
            ".globl unit_fault_" #n "\n" \
            "unit_fault_" #n ":\n\t" \
            ".long " STR(fault) "\n\t" \
            : : "r"(r9) : "r10", "fr1", "v1", "memory"); \
        break;
    CASES(X)
#undef X
    }
    syscall1_noreturn(SYS_PPU_THREAD_EXIT, 0);
    for (;;) { }
}

/* One register of a PPU thread through 906. The first call polls until
 * the thread has stopped. */
static unsigned int read_register(unsigned long long id, unsigned int reg_class,
                                  unsigned long long *value)
{
    unsigned int polls;
    unsigned int rc = NOT_STOPPED;

    thread_ref[0] = 0; /* a PPU thread */
    thread_ref[1] = 0;
    thread_ref[2] = (unsigned int)(id >> 32);
    thread_ref[3] = (unsigned int)id;
    selector[0] = reg_class;
    selector[1] = 0;
    out[0] = out[1] = 0;
    for (polls = 0; polls < STOP_POLLS && rc == NOT_STOPPED; polls++) {
        if (polls)
            (void)syscall1_s32(SYS_TIMER_USLEEP, POLL_US);
        rc = (unsigned int)syscall3_s32(DBG_READ_THREAD_REGISTER, EA(thread_ref),
                                        EA(selector), EA(out));
    }
    *value = out[0];
    return rc;
}

/* Takes one event from the queue, if it holds one. */
static unsigned int take_event(void)
{
    event_count = 0;
    memset(&event, 0, sizeof(event));
    (void)syscall4_s32(SYS_EVENT_QUEUE_TRYRECEIVE, queue_id, EA(&event), 1,
                       EA(&event_count));
    return event_count;
}

/* Creates case c's child and reads the stopped child. Returns the create's
 * return code. */
static unsigned int observe_case(unsigned int c)
{
    const unsigned int at = HEADER_WORDS + CASE_WORDS * c;
    unsigned long long value = 0;
    unsigned int polls, rc, first;

    progress(16 * c + 2);
    rc = (unsigned int)cgov_ppu_thread_create(
        &tid[c], make_thread_param(&param[c], (const void *)&child), c, 0,
        CHILD_PRIO, STACK_SIZE, THREAD_JOINABLE, 0);
    if (rc != 0)
        return rc;

    progress(16 * c + 3);
    for (polls = 0; polls < EVENT_POLLS && !result[at + 3]; polls++) {
        (void)syscall1_s32(SYS_TIMER_USLEEP, POLL_US);
        result[at + 3] = take_event() && event.data2 == tid[c];
    }
    if (!result[at + 3])
        return 0;
    put64(at + 12, event.data1);

    progress(16 * c + 4);
    first = read_register(tid[c], CLASS_PC, &value);
    result[at + 4] = value == EA(cases[c].at);
    rc = read_register(tid[c], CLASS_MSR, &value);
    put64(at + 6, value);
    result[at + 5] = first ? first : rc;
    return 0;
}

/* Brings up the RSX context, which maps local memory. Returns the first
 * nonzero return code, or 0. */
static unsigned int map_local(void)
{
    sys_mem_addr_t host = 0;
    gcmConfiguration config;
    unsigned int rc;

    rc = (unsigned int)sysMemoryAllocate(HOST_SIZE, SYS_MEMORY_PAGE_SIZE_1M, &host);
    if (rc == 0)
        rc = (unsigned int)rsxInit(&context, CMD_SIZE, HOST_SIZE, (void *)(unsigned long)host);
    if (rc == 0) {
        gcmGetConfiguration(&config);
        local = (unsigned long)(void *)config.localAddress;
    }
    return rc;
}

/* Runs case c from its 944 to the end of its child. Returns 0 if the next
 * case must not run. */
static int run_case(unsigned int c)
{
    const unsigned int at = HEADER_WORDS + CASE_WORDS * c;
    unsigned int i, rc;

    if (cases[c].kind == LOCAL && !local) {
        progress(16 * c + 7);
        result[at + 2] = map_local();
        if (!local)
            return 0;
    }
    address = cases[c].kind == LOCAL ? local + LOCAL_OFFSET : hole;
    result[at + 11] = (unsigned int)address;

    progress(16 * c + 1);
    result[at + 2] = (unsigned int)syscall1_s32(DBG_INITIALIZE_PPU_EXCEPTION_HANDLER,
                                                queue_id);
    if (result[at + 2] != 0)
        return 0;
    result[at + 2] = observe_case(c);

    progress(16 * c + 5);
    rc = (unsigned int)syscall1_s32(DBG_FINALIZE_PPU_EXCEPTION_HANDLER, queue_id);
    if (result[at + 2] == 0)
        result[at + 2] = rc;
    if (rc != 0)
        return 0;
    for (i = 0; i < DRAIN_LIMIT && take_event(); i++) { }
    if (!result[at + 3])
        return 0;

    progress(16 * c + 6);
    memset((void *)control, 0, sizeof(control));
    control[2] = (unsigned int)(tid[c] >> 32);
    control[3] = (unsigned int)tid[c];
    control[4] = SKIP;
    result[at + 8] = (unsigned int)syscall2_s32(DBG_CONTINUE_THREADS, EA(control), 1);
    result[at + 9] = control[4];
    (void)syscall1_s32(SYS_TIMER_USLEEP, SETTLE_US);
    result[at + 10] = (unsigned int)syscall2_s32(SYS_PPU_THREAD_GET_PRIORITY, tid[c],
                                                 EA(&prio));
    result[7] = c + 1;
    return result[at + 2] == 0 && result[at + 8] == 0 && result[at + 9] == 0;
}

int main(void)
{
    /* The end of the page that holds the start of the TOC. */
    const unsigned long edge = ((toc_pointer() - TOC_BIAS) | (PAGE_SIZE - 1)) + 1;
    unsigned int c;

    memset((void *)result, 0, sizeof(result));
    for (c = 0; c < CASE_COUNT; c++) {
        result[HEADER_WORDS + CASE_WORDS * c] = cases[c].use;
        result[HEADER_WORDS + CASE_WORDS * c + 1] = cases[c].fault;
        result[HEADER_WORDS + CASE_WORDS * c + 8] = SKIP;
    }
    hole = edge;
    result[2] = (unsigned int)syscall2_s32(SYS_MEMORY_GET_PAGE_ATTRIBUTE, edge - 4,
                                           EA(attribute));
    result[3] = (unsigned int)syscall2_s32(SYS_MEMORY_GET_PAGE_ATTRIBUTE, edge, EA(attribute));
    if (result[2] != 0 || result[3] == 0)
        goto done;

    result[4] = (unsigned int)syscall4_s32(SYS_EVENT_QUEUE_CREATE, EA(&queue_id),
                                           EA(queue_attr), 0, 32);
    if (result[4] != 0)
        goto done;
    result[5] = (unsigned int)syscall1_s32(DBG_FINALIZE_PPU_EXCEPTION_HANDLER, queue_id);
    if (result[5] == NOT_ARRANGED) {
        for (c = 0; c < CASE_LIMIT; c++) {
            if (!run_case(c))
                break;
        }
    }
    result[6] = (unsigned int)syscall2_s32(SYS_EVENT_QUEUE_DESTROY, queue_id, 0);
done:
    result[0] = DONE;
    result[1] = 0;
    cgov_write_frame(result, sizeof(result));
    return 0;
}
