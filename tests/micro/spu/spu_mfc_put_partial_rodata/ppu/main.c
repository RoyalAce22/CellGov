/* PPU program: SPU puts that start in a writable page and run into the
 * page of the program's read-only data with the page boundary inside a
 * 128-byte line of the put, to see whether a refused put lands the
 * bytes in front of the page one by one or by whole lines.
 *
 * The program links with its read-write segment first, filling its
 * 64 KiB page (bss to the page end), and its read-only segment at the
 * start of the next page. Let R be the address of the read-only page.
 * The probe runs the spu_mfc_put_partial_rodata SPU program once per
 * case, each in a fresh one-thread group whose exception event goes to
 * one PPU event queue, and records what the kernel and the SPU report.
 *
 * Cases (the put's address and size):
 *   0  R - 64, 128: 64 bytes in front of R, 64 in the read-only page
 *   1  R - 16, 32: 16 bytes in front of R, 16 in the read-only page
 *   2  R - 64, 256: 64 bytes in front of R, 192 in the read-only page
 *   3  R - 128, 128: the line in front of R, the reference
 * A put writes 0xA5A5A5A5 words. Before each case the PPU fills the 128
 * bytes below R with the words 0x7A110000 + index, clears the SPU
 * report and writes a progress frame. A run that stops inside a case
 * leaves that frame.
 *
 * Per case: create the group and its thread, connect the queue to the
 * group's exception event, start the group, receive one event (1 s
 * timeout), terminate the group, join it, disconnect the event and
 * destroy the group. A case whose put completes sends no event: its
 * receive times out and its group has already ended when the PPU
 * terminates it.
 *
 * Result frame (16 + 96 * CASE_COUNT bytes, big-endian):
 *   +0   u32 failed step (case << 8 | step, 0 = none; 0x8000 | case for
 *        a progress frame), u32 the failed step's return code, or the
 *        queue destroy's answer when no step failed, u32 CASE_COUNT,
 *        u32 R
 *   +16 + 96k, case k:
 *        u32 receive's answer, u32 the event source's low word,
 *        u32 data2 high (SPU_NPC), u32 data2 low (cause),
 *        u32 data3 high, u32 data3 low,
 *        u32 terminate's answer, u32 join's answer, u32 join cause,
 *        u32 join status, u32 disconnect's answer, u32 destroy's answer,
 *        u32 the SPU's EXIT_DONE when it finished the put, else 0,
 *        u32 the size the SPU reported, u32 the SPU's first local-store
 *        word, u32 the word at R - 128 afterwards,
 *        u32 the event source's high word, u32 the put's address,
 *        u32 the put's size, u32 the word at R - 68 afterwards,
 *        u32 the word at R - 64 afterwards, u32 the word at R - 20
 *        afterwards, u32 the word at R - 16 afterwards, u32 the word at
 *        R - 4 afterwards
 */

#include <string.h>

#include <sys/process.h>
#include <sys/spu.h>
#include <sys/event_queue.h>
#include <lv2/spu.h>

#include "cgov_out.h"
#include "cgov_spu_load.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define CASE_COUNT 4
#define RECORD 96
#define RESULT_BYTES (16 + RECORD * CASE_COUNT)
#define EVENT_EXCEPTION 2
#define RECEIVE_USEC 1000000ull
#define TERMINATE_STATUS 0x7E57
#define PROGRESS 0x8000u

static unsigned char results[RESULT_BYTES] __attribute__((aligned(128)));
static const unsigned int ro_line[32] __attribute__((aligned(128))) = {
    0x5EED0001u, 0x5EED0001u,
};
static const unsigned int PAGE_64K = 0x10000u;
/* Bytes below R where each put starts, and its size. */
static const unsigned int BELOW[CASE_COUNT] = { 64, 16, 64, 128 };
static const unsigned int SIZE[CASE_COUNT] = { 128, 32, 256, 128 };
static volatile unsigned int report[4] __attribute__((aligned(128)));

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
    sys_event_queue_t queue;
    sys_event_queue_attr_t qattr;
    unsigned int ro = (unsigned int)(unsigned long)ro_line;
    unsigned int page = ro & ~(PAGE_64K - 1);
    volatile unsigned int *below = (volatile unsigned int *)(unsigned long)(page - 128);
    unsigned int i;

    memset(results, 0, sizeof(results));
    put_u32(8, CASE_COUNT);
    put_u32(12, page);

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
        unsigned int at = 16 + RECORD * k;
        unsigned int target = page - BELOW[k];
        sys_spu_group_t group;
        sys_spu_thread_t thread;
        sys_event_t event;
        unsigned int cause = 0xFFFFFFFF, status = 0xFFFFFFFF;

        for (i = 0; i < 32; i++)
            below[i] = 0x7A110000u + i;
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
        thrargs.arg1 = (u64)target;
        /* The SPU start file passes main only arg0 to arg2, so the
         * report address rides in arg2's high word. */
        thrargs.arg2 = (u64)(unsigned long)report << 32 | SIZE[k];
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
        put_u32(at + 64, (unsigned int)(event.source >> 32));
        put_u32(at + 8, (unsigned int)(event.data_2 >> 32));
        put_u32(at + 12, (unsigned int)event.data_2);
        put_u32(at + 16, (unsigned int)(event.data_3 >> 32));
        put_u32(at + 20, (unsigned int)event.data_3);

        put_u32(at + 24, (unsigned int)sysSpuThreadGroupTerminate(group, TERMINATE_STATUS));
        put_u32(at + 28, (unsigned int)sysSpuThreadGroupJoin(group, &cause, &status));
        put_u32(at + 32, cause);
        put_u32(at + 36, status);
        put_u32(at + 40, (unsigned int)sysSpuThreadGroupDisconnectEvent(group, EVENT_EXCEPTION));
        put_u32(at + 44, (unsigned int)sysSpuThreadGroupDestroy(group));

        put_u32(at + 48, report[0]);
        put_u32(at + 52, report[1]);
        put_u32(at + 56, report[2]);
        put_u32(at + 60, below[0]);
        put_u32(at + 68, target);
        put_u32(at + 72, SIZE[k]);
        put_u32(at + 76, below[15]);
        put_u32(at + 80, below[16]);
        put_u32(at + 84, below[27]);
        put_u32(at + 88, below[28]);
        put_u32(at + 92, below[31]);
    }

    put_u32(4, (unsigned int)sysEventQueueDestroy(queue, SYS_EVENT_QUEUE_FORCE_DESTROY));
    cgov_write_frame(results, RESULT_BYTES);
    sysSpuImageClose(&image);
    return 0;
}
