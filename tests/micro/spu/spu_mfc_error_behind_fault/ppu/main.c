/* PPU program: what an MFC command with bad parameters raises when it
 * waits behind another command of the same MFC, and what becomes of that
 * other command.
 *
 * It runs the spu_mfc_error_behind_fault SPU program once per case, each
 * in a fresh one-thread group whose exception event goes to one PPU
 * event queue. The first command of a case is a put with tag 1. The
 * second command has a bad effective address or a bad tag word. The
 * kernel sends one event for each exception, so the events of a case
 * tell which command raised one, and in which order.
 *
 * The first command of each case:
 *    0-1    none
 *    2-12   128 bytes to the program's read-only data
 *   13-17   128 bytes to the page after the program's data
 *   18-19   128 bytes to writable storage
 *   20-23   16 KiB to writable storage
 *
 * The case word (CASES) names the second command and tells whether the
 * SPU waits about 1 ms between the two. The header comment of spu/main.c
 * has its bits.
 *
 * The page after the data is the 64 KiB page behind the last one that
 * holds the program's uninitialized data. The program does not map it,
 * and does not know whether the system does. The program header of the
 * running program gives its address.
 *
 * Per case: clear the report line, the target line of the second command
 * and the landing area of the first one, create the group and its
 * thread, connect the queue to the group's exception event, start the
 * group, receive three events (1 s, then 200 ms twice), terminate the
 * group, join it, disconnect the event and destroy the group. Before
 * each case the PPU writes a progress frame, so a run that stops inside
 * a case leaves that frame.
 *
 * Result frame (16 + 116 * CASE_COUNT bytes, big-endian u32):
 *   +0   failed step (case << 8 | step, 0 = none; 0x8000 | case for a
 *        progress frame)
 *   +4   the failed step's return code, or the queue destroy's answer
 *   +8   CASE_COUNT
 *   +12  the address of the page after the data
 *   +16 + 116k, case k:
 *     +0   the case word that the SPU got
 *     +4   the first command's effective address
 *     +8   event 1: the receive's answer, the source's low word, data2
 *          high (SPU_NPC), data2 low (cause), data3 low; the last four
 *          are 0 when no event came
 *     +28  event 2, the same five words
 *     +48  event 3, the same five words
 *     +68  terminate's answer, join's answer, join cause, join status
 *     +84  destroy's answer
 *     +88  the report's four words
 *     +104 the target line's second word
 *     +108 the 128-byte lines of the landing area that the first command
 *          wrote
 *     +112 the index of the first line that it did not write
 */

#include <string.h>

#include <sys/process.h>
#include <sys/spu.h>
#include <sys/event_queue.h>
#include <lv2/spu.h>

#include "cgov_out.h"
#include "cgov_spu_load.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define CASE_COUNT 24
#define CASE_BYTES 116
#define RESULT_BYTES (16 + CASE_BYTES * CASE_COUNT)
#define EVENTS 3
#define EVENT_EXCEPTION 2
#define FIRST_USEC 1000000ull
#define NEXT_USEC 200000ull
#define TERMINATE_STATUS 0x7E57
#define TARGET_VALUE 0x5EED0000u
#define PROGRESS 0x8000u
#define TEXT_BASE 0x10000u
#define PAGE_64K 0x10000u
#define LANDING_LINES 128

/* The case word: the second command, then these bits. */
#define PUT  0x10u
#define LATE 0x20u
#define LONG 0x40u

static const unsigned int CASES[CASE_COUNT] = {
    1, 5,
    PUT, PUT | 1, PUT | 2, PUT | 3, PUT | 4, PUT | 5,
    PUT | LATE | 1, PUT | LATE | 2, PUT | LATE | 3, PUT | LATE | 4, PUT | LATE | 5,
    PUT, PUT | 1, PUT | 2, PUT | 3, PUT | 4,
    PUT | 1, PUT | 2,
    PUT | LONG | 1, PUT | LONG | 2, PUT | LONG | 4, PUT | LONG | LATE | 2,
};
/* The first case whose first command goes to the page after the data, and
 * the first one whose first command goes to writable storage. */
#define FIRST_AFTER_DATA 13
#define FIRST_WRITABLE 18

static unsigned char results[RESULT_BYTES] __attribute__((aligned(128)));
static const unsigned int ro_line[32] __attribute__((aligned(128))) = {
    TARGET_VALUE | 1, TARGET_VALUE | 1,
};
/* The report line, then the target line of the second command. */
static volatile unsigned int shared[64] __attribute__((aligned(256)));
static volatile unsigned int landing[LANDING_LINES * 32] __attribute__((aligned(128)));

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
    unsigned int k, e, i;
    sys_event_queue_t queue;
    sys_event_queue_attr_t qattr;
    const volatile unsigned char *elf =
        (const volatile unsigned char *)(unsigned long)TEXT_BASE;
    unsigned int phoff = *(const volatile unsigned int *)(elf + 36);
    /* Program header 3 holds the uninitialized data. */
    const volatile unsigned char *ph = elf + phoff + 56 * 3;
    unsigned int bss_end = *(const volatile unsigned int *)(ph + 20)
                         + *(const volatile unsigned int *)(ph + 44);
    unsigned int after_data = (bss_end + PAGE_64K - 1) & ~(PAGE_64K - 1);

    memset(results, 0, sizeof(results));
    put_u32(8, CASE_COUNT);
    put_u32(12, after_data);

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
        unsigned int at = 16 + CASE_BYTES * k;
        unsigned int first_ea = k < FIRST_AFTER_DATA ? (unsigned int)(unsigned long)ro_line
                              : k < FIRST_WRITABLE ? after_data
                              : (unsigned int)(unsigned long)landing;
        sys_spu_group_t group;
        sys_spu_thread_t thread;
        unsigned int cause = 0xFFFFFFFF, status = 0xFFFFFFFF;
        unsigned int landed = 0, gap = LANDING_LINES;

        memset((void *)shared, 0, sizeof(shared));
        memset((void *)landing, 0, sizeof(landing));
        put_u32(0, PROGRESS | k);
        cgov_write_frame(results, RESULT_BYTES);
        put_u32(0, 0);

        put_u32(at, CASES[k]);
        put_u32(at + 4, first_ea);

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
        thrargs.arg1 = (u64)first_ea;
        /* The SPU start file passes main only arg0 to arg2, so the
         * report address rides in arg2's high word. */
        thrargs.arg2 = (u64)(unsigned long)shared << 32 | CASES[k];
        ret = sysSpuThreadInitialize(&thread, group, 0, &image, &thrattr, &thrargs);
        if (ret != 0)
            return fail(k << 8 | 7, ret);

        ret = sysSpuThreadGroupConnectEvent(group, queue, EVENT_EXCEPTION);
        if (ret != 0)
            return fail(k << 8 | 8, ret);

        ret = sysSpuThreadGroupStart(group);
        if (ret != 0)
            return fail(k << 8 | 9, ret);

        for (e = 0; e < EVENTS; e++) {
            unsigned int to = at + 8 + 20 * e;
            sys_event_t event;
            int received = sysEventQueueReceive(queue, &event,
                                                e == 0 ? FIRST_USEC : NEXT_USEC);
            put_u32(to, (unsigned int)received);
            /* A receive that times out leaves other values here. */
            if (received != 0)
                continue;
            put_u32(to + 4, (unsigned int)event.source);
            put_u32(to + 8, (unsigned int)(event.data_2 >> 32));
            put_u32(to + 12, (unsigned int)event.data_2);
            put_u32(to + 16, (unsigned int)event.data_3);
        }

        put_u32(at + 68, (unsigned int)sysSpuThreadGroupTerminate(group, TERMINATE_STATUS));
        put_u32(at + 72, (unsigned int)sysSpuThreadGroupJoin(group, &cause, &status));
        put_u32(at + 76, cause);
        put_u32(at + 80, status);
        ret = sysSpuThreadGroupDisconnectEvent(group, EVENT_EXCEPTION);
        if (ret != 0)
            return fail(k << 8 | 10, ret);
        put_u32(at + 84, (unsigned int)sysSpuThreadGroupDestroy(group));

        for (i = 0; i < 4; i++)
            put_u32(at + 88 + 4 * i, shared[i]);
        put_u32(at + 104, shared[33]);
        for (i = 0; i < LANDING_LINES; i++) {
            if (landing[32 * i] != 0)
                landed++;
            else if (gap == LANDING_LINES)
                gap = i;
        }
        put_u32(at + 108, landed);
        put_u32(at + 112, gap);
    }

    put_u32(4, (unsigned int)sysEventQueueDestroy(queue, SYS_EVENT_QUEUE_FORCE_DESTROY));
    cgov_write_frame(results, RESULT_BYTES);
    sysSpuImageClose(&image);
    return 0;
}
