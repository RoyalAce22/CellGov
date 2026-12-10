/* PPU program: an SPU putqlluc on a line of the RSX label block.
 *
 * It brings an RSX context up through libgcm as rsx_label_write_poll
 * does, so that the label block is mapped. Then it runs the
 * spu_rsx_label_putqlluc SPU program once per case, each in a fresh
 * one-thread group whose exception event goes to one PPU event queue,
 * and records what the kernel and the SPU report.
 *
 * Cases (the address):
 *   0  a putqlluc on a 128-byte line of program data, the reference
 *   1  a putqlluc on label 64's line, at the line's first byte
 *   2  a putqlluc at label 64's address plus 0x14, inside the line
 *
 * Before each case the PPU writes TARGET_VALUE | case to the word at the
 * case's address with a plain store, clears the SPU report, and writes a
 * progress frame. A run that stops inside a case leaves that frame.
 *
 * Per case: create the group and its thread, connect the queue to the
 * group's exception event, start the group, receive one event (1 s
 * timeout), terminate the group, join it, disconnect the event and
 * destroy the group.
 *
 * Nothing here sends an RSX command: the RSX context only maps the
 * label block. See tests/micro/console_crashes.md.
 *
 * Result frame (16 + 84 * CASE_COUNT bytes, big-endian):
 *   +0   u32 failed step (case << 8 | step, 0 = none; 0x8000 | case for
 *        a progress frame), u32 the failed step's return code, or the
 *        queue destroy's answer when no step failed, u32 CASE_COUNT,
 *        u32 label 64's address
 *   +16 + 84k, case k:
 *        u32 receive's answer, u32 the event source's low word,
 *        u32 data2 high (SPU_NPC), u32 data2 low (cause),
 *        u32 data3 high, u32 data3 low,
 *        u32 terminate's answer, u32 join's answer, u32 join cause,
 *        u32 join status, u32 disconnect's answer, u32 destroy's answer,
 *        u32 the SPU's EXIT_DONE when it finished the command, else 0,
 *        u32 the tag status the SPU read, u32 the first word of the
 *        SPU's local-store line, u32 the line's first word afterwards,
 *        u32 the event source's high word, u32 data1 high, u32 data1
 *        low, u32 the group id and u32 the thread id the PPU got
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

#define CASE_COUNT 3
#define RECORD_BYTES 84
#define RESULT_BYTES (16 + RECORD_BYTES * CASE_COUNT)
#define EVENT_EXCEPTION 2
#define RECEIVE_USEC 1000000ull
#define TERMINATE_STATUS 0x7E57
#define LABEL 64
#define TARGET_VALUE 0x5EED0000u
#define HOST_SIZE (1024 * 1024)
#define CMD_SIZE 0x10000
#define PROGRESS 0x8000u

/* 0 the program-data line, 1 the label line. */
static const unsigned int ON_LABEL[CASE_COUNT] = { 0, 1, 1 };
/* The byte offset of the case's address from its line's first byte. */
static const unsigned int OFFSET[CASE_COUNT] = { 0, 0, 0x14 };

static unsigned char results[RESULT_BYTES] __attribute__((aligned(128)));
static volatile unsigned int data_line[32] __attribute__((aligned(128)));
static volatile unsigned int report[4] __attribute__((aligned(128)));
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

static const char SPU_ELF_PATH[] = "/app_home/spu_main.elf";

static sysSpuImage image;
static sysSpuThreadGroupAttribute grpattr;
static sysSpuThreadAttribute thrattr;
static sysSpuThreadArgument thrargs;

int main(void)
{
    int ret;
    unsigned int k;
    sys_mem_addr_t host = 0;
    sys_event_queue_t queue;
    sys_event_queue_attr_t qattr;
    volatile unsigned int *label;

    memset(results, 0, sizeof(results));
    put_u32(8, CASE_COUNT);

    ret = sysMemoryAllocate(HOST_SIZE, SYS_MEMORY_PAGE_SIZE_1M, &host);
    if (ret != 0)
        return fail(1, ret);
    ret = rsxInit(&context, CMD_SIZE, HOST_SIZE, (void *)(unsigned long)host);
    if (ret != 0)
        return fail(2, ret);
    label = gcmGetLabelAddress(LABEL);
    if (label == 0)
        return fail(3, 0);
    put_u32(12, (unsigned int)(unsigned long)label);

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
        volatile unsigned int *target = (volatile unsigned int *)
            ((unsigned char *)(ON_LABEL[k] ? label : data_line) + OFFSET[k]);
        sys_spu_group_t group;
        sys_spu_thread_t thread;
        sys_event_t event;
        unsigned int cause = 0xFFFFFFFF, status = 0xFFFFFFFF;

        *target = TARGET_VALUE | k;
        memset((void *)report, 0, sizeof(report));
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
        thrargs.arg0 = (u64)(unsigned long)target;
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
        put_u32(at + 64, (unsigned int)(event.source >> 32));
        put_u32(at + 68, (unsigned int)(event.data_1 >> 32));
        put_u32(at + 72, (unsigned int)event.data_1);
        put_u32(at + 76, (unsigned int)group);
        put_u32(at + 80, (unsigned int)thread);

        put_u32(at + 24, (unsigned int)sysSpuThreadGroupTerminate(group, TERMINATE_STATUS));
        put_u32(at + 28, (unsigned int)sysSpuThreadGroupJoin(group, &cause, &status));
        put_u32(at + 32, cause);
        put_u32(at + 36, status);
        put_u32(at + 40, (unsigned int)sysSpuThreadGroupDisconnectEvent(group, EVENT_EXCEPTION));
        put_u32(at + 44, (unsigned int)sysSpuThreadGroupDestroy(group));

        put_u32(at + 48, report[0]);
        put_u32(at + 52, report[1]);
        put_u32(at + 56, report[2]);
        put_u32(at + 60, *target);
    }

    put_u32(4, (unsigned int)sysEventQueueDestroy(queue, SYS_EVENT_QUEUE_FORCE_DESTROY));
    cgov_write_frame(results, RESULT_BYTES);
    sysSpuImageClose(&image);
    return 0;
}
