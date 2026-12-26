/* PPU probe: RA and RS at the interrupt of a popcntb.
 *
 * The PPE does not implement popcntb. A child thread runs one, and main
 * reads the child's registers after the interrupt and before the kernel
 * removes the child:
 *
 *   1. Main gives the id of its event queue to system call 944. From
 *      then on, a thread of this process that takes a fatal interrupt
 *      stops, and the kernel sends an event to the queue. No other
 *      thread stops.
 *   2. The child sets r28 and r29 and runs popcntb r28,r29.
 *   3. Main receives the event and reads the stopped child's PC, r28
 *      and r29 with system call 906.
 *   4. Main ends the arrangement with 945 and continues the stopped
 *      child with 903. The child takes the same interrupt again, and the
 *      kernel removes it, as in the ppu_invalid_load_kept_registers
 *      probe.
 *
 * The kernel can refuse 945 to a process that it lets send 944, and the
 * stopped child would then stay. Main therefore sends 945 once before the
 * 944, and starts no child unless the answer is NOT_ARRANGED, which shows
 * that the kernel accepts the call.
 *
 * Every wait is a bounded poll. Main writes a progress record before each
 * step, so a run that ends at a step leaves that record.
 *
 * The byte counts of the r29 value differ from the r28 value in every
 * byte, so r28 shows whether the word wrote RA. The word is emitted with
 * .long, and a label marks it, so main can compare the PC that 906
 * returned with its address.
 *
 * Payload (big-endian u32 words):
 *   0   DONE ("KEPT") once main finished, PROGRESS ("PROG") in a
 *       progress record
 *   1   the step a progress record names (0 otherwise): 1 the set-up, 2
 *       the first 945, 3 the 944, 4 the create, 5 the wait for the event,
 *       6 the register reads, 7 the 945, 8 the continue
 *   2   the queue create's return code
 *   3   the return code of the 945 sent before the 944
 *   4   the return code of the 944, SKIP if it was not sent
 *   5   the child's create and start return code, SKIP if it did not run
 *   6   1 once the event arrived, 0 if none did
 *   7   1 if the child passed the instruction
 *   8..9    the event's source, high and low word
 *   10..11  the event's first data doubleword
 *   12  1 if the second data doubleword is the child's thread id
 *   13  1 if the stopped child's PC is the address of the popcntb, or else
 *       the low 32 bits of the PC
 *   14  the first nonzero return code of the three 906 calls, or 0
 *   15  zero
 *   16..17  r28 (RA), high and low word
 *   18..19  r29 (RS), high and low word
 *   20  the return code of the 945 after the 944, SKIP if it was not sent
 *   21  the return code of 903, SKIP if it was not sent
 *   22  the per-thread answer of 903
 *   23  the queue destroy's return code
 */

#include <string.h>

#include <sys/process.h>

#include "cgov_out.h"
#include "cgov_lv2.h"
#include "cgov_ppu.h"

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
#define CLASS_GPR 3
#define CLASS_PC  9
/* 906 on a thread that has not stopped yet. */
#define NOT_STOPPED 0x8001040Du
/* 945 in a process with no arrangement
 * [OFW-4.93 lv2_kernel a:0x800000000008e938-0x800000000008e950]. */
#define NOT_ARRANGED 0x8001042Bu

#define WORDS 24
#define DONE     0x4B455054u /* "KEPT" */
#define PROGRESS 0x50524F47u /* "PROG" */
#define SKIP     0x5C1F5C1Fu

#define THREAD_JOINABLE 1
#define CHILD_PRIO 1000
#define STACK_SIZE 0x4000
#define EVENT_POLLS 400   /* times POLL_US: two seconds */
#define STOP_POLLS  200   /* times POLL_US: one second */
#define DRAIN_LIMIT 4     /* the kernel sends one event as 945 runs */
#define POLL_US     5000
#define SETTLE_US   50000

#define EA(p) ((u64)(unsigned long)(p))

struct sys_event {
    unsigned long long source;
    unsigned long long data1;
    unsigned long long data2;
    unsigned long long data3;
};

/* sys_event_queue_attribute_t: protocol@0 (FIFO), type@4 (PPU queue),
 * name@8. */
static const unsigned int queue_attr[4] __attribute__((aligned(8))) = { 1, 1, 0, 0 };

/* What r28 and r29 hold before the word. */
static const unsigned long long preset[2] __attribute__((aligned(8))) = {
    0xA0A1A2A3B0B1B21Cull, 0xA0A1A2A3B0B1B21Dull
};

/* The label on the popcntb, in child(). */
extern const unsigned int kept_popcntb[];

static volatile unsigned int result[WORDS] __attribute__((aligned(128)));
static volatile unsigned int passed;
static struct cg_thread_param param __attribute__((aligned(8)));
static unsigned long long tid;
static volatile unsigned int queue_id __attribute__((aligned(8)));
static struct sys_event event __attribute__((aligned(8)));
static volatile unsigned int event_count __attribute__((aligned(8)));
static unsigned int thread_ref[4] __attribute__((aligned(16)));
static unsigned int selector[2] __attribute__((aligned(8)));
static volatile unsigned long long out[2] __attribute__((aligned(16)));
static volatile unsigned int control[6] __attribute__((aligned(16)));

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

/* One copy only: the asm defines a label. */
static void __attribute__((noinline, noclone)) child(u64 unused)
{
    (void)unused;
    __asm__ volatile(
        "ld 28, 0(%0)\n\t"
        "ld 29, 8(%0)\n\t"
        ".globl kept_popcntb\n"
        "kept_popcntb:\n\t"
        ".long 0x7FBC00F4\n\t" /* popcntb r28,r29 */
        : : "b"(preset)
        : "r28", "r29", "memory");
    passed = 1;
    __sync_synchronize();
    syscall1_noreturn(SYS_PPU_THREAD_EXIT, 0);
    for (;;) { }
}

/* One register of the child through 906. The first call polls until the
 * thread has stopped. */
static unsigned int read_register(unsigned int reg_class, unsigned int index,
                                  unsigned long long *value)
{
    unsigned int polls;
    unsigned int rc = NOT_STOPPED;

    thread_ref[0] = 0; /* a PPU thread */
    thread_ref[1] = 0;
    thread_ref[2] = (unsigned int)(tid >> 32);
    thread_ref[3] = (unsigned int)tid;
    selector[0] = reg_class;
    selector[1] = index;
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

/* Creates the child and reads the registers of the stopped child. */
static void observe(void)
{
    unsigned long long value = 0;
    unsigned int i, polls, rc, first;
    unsigned int arrived = 0;

    progress(4);
    result[5] = (unsigned int)cgov_ppu_thread_create(
        &tid, make_thread_param(&param, (const void *)&child), 0, 0,
        CHILD_PRIO, STACK_SIZE, THREAD_JOINABLE, 0);
    if (result[5] != 0)
        return;

    progress(5);
    for (polls = 0; polls < EVENT_POLLS && !arrived && !passed; polls++) {
        (void)syscall1_s32(SYS_TIMER_USLEEP, POLL_US);
        arrived = take_event();
    }
    result[7] = passed;
    if (!arrived)
        return;
    result[6] = 1;
    put64(8, event.source);
    put64(10, event.data1);
    result[12] = event.data2 == tid;

    progress(6);
    first = read_register(CLASS_PC, 0, &value);
    result[13] = value == EA(kept_popcntb) ? 1 : (unsigned int)value;
    for (i = 0; i < 2; i++) {
        rc = read_register(CLASS_GPR, 28 + i, &value);
        put64(16 + 2 * i, value);
        if (first == 0)
            first = rc;
    }
    result[14] = first;
}

/* Continues the stopped child, now with no event queue to stop it. */
static void continue_child(void)
{
    progress(8);
    memset((void *)control, 0, sizeof(control));
    control[2] = (unsigned int)(tid >> 32);
    control[3] = (unsigned int)tid;
    control[4] = SKIP;
    result[21] = (unsigned int)syscall2_s32(DBG_CONTINUE_THREADS, EA(control), 1);
    result[22] = control[4];
    (void)syscall1_s32(SYS_TIMER_USLEEP, SETTLE_US);
}

int main(void)
{
    unsigned int i;

    memset((void *)result, 0, sizeof(result));
    passed = 0;
    result[4] = result[5] = result[20] = result[21] = SKIP;

    progress(1);
    result[2] = (unsigned int)syscall4_s32(SYS_EVENT_QUEUE_CREATE, EA(&queue_id),
                                           EA(queue_attr), 0, 32);
    if (result[2] != 0)
        goto done;
    progress(2);
    result[3] = (unsigned int)syscall1_s32(DBG_FINALIZE_PPU_EXCEPTION_HANDLER, queue_id);
    if (result[3] == NOT_ARRANGED) {
        progress(3);
        result[4] = (unsigned int)syscall1_s32(DBG_INITIALIZE_PPU_EXCEPTION_HANDLER, queue_id);
        if (result[4] == 0) {
            observe();
            progress(7);
            result[20] =
                (unsigned int)syscall1_s32(DBG_FINALIZE_PPU_EXCEPTION_HANDLER, queue_id);
            for (i = 0; i < DRAIN_LIMIT && take_event(); i++) { }
            if (result[20] == 0 && result[6])
                continue_child();
        }
    }
    result[23] = (unsigned int)syscall2_s32(SYS_EVENT_QUEUE_DESTROY, queue_id, 0);
done:
    result[0] = DONE;
    result[1] = 0;
    cgov_write_frame(result, sizeof(result));
    return 0;
}
