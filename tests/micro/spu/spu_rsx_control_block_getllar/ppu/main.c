/* PPU program: an SPU getllar on lines across the RSX context's control
 * block, the 1 MiB at the base of the context window.
 *
 * It brings an RSX context up through libgcm as rsx_label_write_poll
 * does, so that the context window is mapped. Then it runs the
 * spu_rsx_control_block_getllar SPU program once per case, each in a fresh
 * one-thread group whose exception event goes to one PPU event queue,
 * and records what the kernel and the SPU report.
 *
 * Cases (the address, the block's base being the control register's
 * address less its put offset 0x40):
 *   0  a getllar on a 128-byte line of program data, the reference
 *   1  a getllar on the block's line at offset 0x80, next to the line
 *      that holds the control register
 *   2  a getllar at offset 0x1000, the first 4 KB page boundary
 *   3  a getllar at offset 0x10000, the first 64 KB page boundary
 *   4  a getllar at offset 0x80000, the middle of the block
 *   5  a getllar at offset 0xFFF80, the block's last line
 *
 * Only a getllar: it reads, so it cannot move the FIFO pointers. The PPU
 * never writes the control register. It reads the put, get and
 * reference words before and after each case. Before each case the PPU
 * clears the SPU report and writes a progress frame. A run that stops
 * inside a case leaves that frame.
 *
 * Per case: create the group and its thread, connect the queue to the
 * group's exception event, start the group, receive one event (1 s
 * timeout), terminate the group, join it, disconnect the event and
 * destroy the group.
 *
 * Nothing here sends an RSX command: the RSX context only maps the
 * window. See tests/micro/console_crashes.md.
 *
 * Result frame (16 + 124 * CASE_COUNT bytes, big-endian):
 *   +0   u32 failed step (case << 8 | step, 0 = none; 0x8000 | case for
 *        a progress frame), u32 the failed step's return code, or the
 *        queue destroy's answer when no step failed, u32 CASE_COUNT,
 *        u32 the control register's address
 *   +16 + 124k, case k:
 *        +0   u32 receive's answer, u32 the event source's low word,
 *        +8   u32 data2 high (SPU_NPC), u32 data2 low (cause),
 *        +16  u32 data3 high, u32 data3 low (MFC_DAR),
 *        +24  u32 terminate's answer, u32 join's answer,
 *        +32  u32 join cause, u32 join status,
 *        +40  u32 disconnect's answer, u32 destroy's answer,
 *        +48  u32 the event source's high word, u32 data1 high,
 *        +56  u32 data1 low, u32 the group id,
 *        +64  u32 the thread id,
 *        +68  the SPU's 32-byte report: u32 EXIT_DONE when it finished
 *             the command, else 0, u32 the atomic status, u32 words 0
 *             and 1 of its local-store line, u32 words 16 to 19,
 *        +100 u32 put, get and reference before the case,
 *        +112 u32 put, get and reference after the case
 */

#include <string.h>

#include <sys/memory.h>
#include <sys/process.h>
#include <sys/spu.h>
#include <sys/event_queue.h>
#include <lv2/spu.h>
#include <sys/tty.h>
#include <rsx/gcm_sys.h>
#include <rsx/rsx.h>

#include "cgov_out.h"
#include "cgov_spu_load.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define CASE_COUNT 6
#define RECORD_BYTES 124
#define RESULT_BYTES (16 + RECORD_BYTES * CASE_COUNT)
#define EVENT_EXCEPTION 2
#define RECEIVE_USEC 1000000ull
#define TERMINATE_STATUS 0x7E57
#define DATA_VALUE 0x5EED0000u
#define HOST_SIZE (1024 * 1024)
#define CMD_SIZE 0x10000
#define PROGRESS 0x8000u
#define CONTROL_PUT_OFFSET 0x40ul

/* The offset of each case's line from the control block's base; case 0
 * uses program data and ignores its entry. */
static const unsigned long line_offset[CASE_COUNT] = {
    0, 0x80, 0x1000, 0x10000, 0x80000, 0xFFF80
};

static unsigned char results[RESULT_BYTES] __attribute__((aligned(128)));
static volatile unsigned int data_line[32] __attribute__((aligned(128)));
static volatile unsigned int report[8] __attribute__((aligned(128)));
static gcmContextData *context;

static void put_u32(unsigned int at, unsigned int value)
{
    int i;
    for (i = 0; i < 4; i++)
        results[at + i] = (unsigned char)(value >> (24 - 8 * i));
}

static int __attribute__((noinline)) fail(unsigned int step, int rc)
{
    put_u32(0, step);
    put_u32(4, (unsigned int)rc);
    cgov_write_frame(results, RESULT_BYTES);
    return (int)step;
}

static void put_control(unsigned int at, volatile gcmControlRegister *control)
{
    put_u32(at, control->put);
    put_u32(at + 4, control->get);
    put_u32(at + 8, control->ref);
}

static const char SPU_ELF_PATH[] = "/app_home/spu_main.elf";

static sysSpuImage image;
static sysSpuThreadGroupAttribute grpattr;
static sysSpuThreadAttribute thrattr;
static sysSpuThreadArgument thrargs;

int main(void)
{
    int ret;
    unsigned int k, i;
    sys_mem_addr_t host = 0;
    sys_event_queue_t queue;
    sys_event_queue_attr_t qattr;
    volatile gcmControlRegister *control;
    unsigned long control_ea;

    memset(results, 0, sizeof(results));
    put_u32(8, CASE_COUNT);
    for (i = 0; i < 32; i++)
        data_line[i] = DATA_VALUE | i;

    ret = sysMemoryAllocate(HOST_SIZE, SYS_MEMORY_PAGE_SIZE_1M, &host);
    if (ret != 0)
        return fail(1, ret);
    ret = rsxInit(&context, CMD_SIZE, HOST_SIZE, (void *)(unsigned long)host);
    if (ret != 0)
        return fail(2, ret);
    control = gcmGetControlRegister();
    if (control == 0)
        return fail(3, 0);
    control_ea = (unsigned long)control;
    put_u32(12, (unsigned int)control_ea);

    ret = CGOV_SPU_IMAGE_OPEN(&image, SPU_ELF_PATH);
    if (ret != 0)
        return fail(4, ret);

    memset(&qattr, 0, sizeof(qattr));
    qattr.attr_protocol = SYS_EVENT_QUEUE_FIFO;
    qattr.type = SYS_EVENT_QUEUE_PPU;
    ret = sysEventQueueCreate(&queue, &qattr, SYS_EVENT_QUEUE_KEY_LOCAL, 8);
    if (ret != 0)
        return fail(5, ret);

    for (k = 0; k < CASE_COUNT; k++) {
        unsigned int at = 16 + RECORD_BYTES * k;
        unsigned long target;
        sys_spu_group_t group;
        sys_spu_thread_t thread;
        sys_event_t event;
        unsigned int cause = 0xFFFFFFFF, status = 0xFFFFFFFF;

        if (k == 0)
            target = (unsigned long)data_line;
        else
            target = (control_ea - CONTROL_PUT_OFFSET) + line_offset[k];

        memset((void *)report, 0, sizeof(report));
        put_control(at + 100, control);
        put_u32(0, PROGRESS | k);
        cgov_write_frame(results, RESULT_BYTES);
        put_u32(0, 0);

        memset(&event, 0, sizeof(event));
        memset(&grpattr, 0, sizeof(grpattr));
        grpattr.nsize = 9;
        grpattr.name = "test_grp";
        ret = sysSpuThreadGroupCreate(&group, 1, 100, &grpattr);
        if (ret != 0)
            return fail(k << 8 | 6, ret);

        memset(&thrattr, 0, sizeof(thrattr));
        thrattr.nsize = 9;
        thrattr.name = "test_spu";
        memset(&thrargs, 0, sizeof(thrargs));
        thrargs.arg0 = (u64)target;
        thrargs.arg1 = (u64)(unsigned long)report;
        ret = sysSpuThreadInitialize(&thread, group, 0, &image, &thrattr, &thrargs);
        if (ret != 0)
            return fail(k << 8 | 7, ret);

        ret = sysSpuThreadGroupConnectEvent(group, queue, EVENT_EXCEPTION);
        if (ret != 0)
            return fail(k << 8 | 8, ret);

        ret = sysSpuThreadGroupStart(group);
        if (ret != 0)
            return fail(k << 8 | 9, ret);

        put_u32(at, (unsigned int)sysEventQueueReceive(queue, &event, RECEIVE_USEC));
        put_u32(at + 4, (unsigned int)event.source);
        put_u32(at + 8, (unsigned int)(event.data_2 >> 32));
        put_u32(at + 12, (unsigned int)event.data_2);
        put_u32(at + 16, (unsigned int)(event.data_3 >> 32));
        put_u32(at + 20, (unsigned int)event.data_3);
        put_u32(at + 48, (unsigned int)(event.source >> 32));
        put_u32(at + 52, (unsigned int)(event.data_1 >> 32));
        put_u32(at + 56, (unsigned int)event.data_1);
        put_u32(at + 60, (unsigned int)group);
        put_u32(at + 64, (unsigned int)thread);

        put_u32(at + 24, (unsigned int)sysSpuThreadGroupTerminate(group, TERMINATE_STATUS));
        put_u32(at + 28, (unsigned int)sysSpuThreadGroupJoin(group, &cause, &status));
        put_u32(at + 32, cause);
        put_u32(at + 36, status);
        put_u32(at + 40, (unsigned int)sysSpuThreadGroupDisconnectEvent(group, EVENT_EXCEPTION));
        put_u32(at + 44, (unsigned int)sysSpuThreadGroupDestroy(group));

        for (i = 0; i < 8; i++)
            put_u32(at + 68 + 4 * i, report[i]);
        put_control(at + 112, control);
    }

    put_u32(4, (unsigned int)sysEventQueueDestroy(queue, SYS_EVENT_QUEUE_FORCE_DESTROY));
    cgov_write_frame(results, RESULT_BYTES);
    sysSpuImageClose(&image);
    return 0;
}
