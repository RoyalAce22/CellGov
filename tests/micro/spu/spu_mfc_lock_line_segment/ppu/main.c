/* PPU program: SPU lock-line commands on lines of program segments that
 * the MFC does not translate, to see which cause the MFC raises for
 * each command and whether a read-only line changes it.
 *
 * It runs the spu_mfc_lock_line_segment SPU program once per case, each
 * in a fresh one-thread group whose exception event goes to one PPU
 * event queue, and records what the kernel and the SPU report.
 *
 * The build links with a copy of the PSL1GHT link script that adds a
 * segment. The program headers are then:
 *   program header 0  the text, flags R X, no SPU flags, at 0x10000
 *   program header 1  the PPU data, flags RW, no SPU flags, at the next
 *                     64 KiB page
 *   program header 2  the read-only data, flags R with SPU read
 *   program header 3  the plain read-only data, flags R, no SPU flags,
 *                     which holds one line
 *   program header 4  the uninitialized data, flags RW with SPU read and
 *                     write
 *
 * Cases (the command, then the line):
 *   0  putllc,   a line of the uninitialized data, the reference
 *   1  putlluc,  a line of the uninitialized data, the reference
 *   2  putllc,   a line of the PPU data
 *   3  putlluc,  a line of the PPU data
 *   4  putqlluc, a line of the PPU data
 *   5  putllc,   a line of the plain read-only data
 *   6  putlluc,  a line of the plain read-only data
 *   7  putqlluc, a line of the plain read-only data
 *   8  getllar,  a line of the plain read-only data
 *
 * Before each case the PPU clears the SPU report, marks the two
 * writable lines and writes a progress frame. A run that stops inside a
 * case leaves that frame.
 *
 * Per case: create the group and its thread, connect the queue to the
 * group's exception event, start the group, receive one event (1 s
 * timeout), terminate the group, join it, disconnect the event and
 * destroy the group. A case whose command completes sends no event: its
 * receive times out and its group has already ended when the PPU
 * terminates it.
 *
 * Result frame (96 + 76 * CASE_COUNT bytes, big-endian):
 *   +0   u32 failed step (case << 8 | step, 0 = none; 0x8000 | case for
 *        a progress frame), u32 the failed step's return code, or the
 *        queue destroy's answer when no step failed, u32 CASE_COUNT,
 *        u32 0
 *   +16  for program headers 0 to 4: u32 p_flags, u32 p_vaddr,
 *        u32 p_memsz, u32 p_type
 *   +96 + 76k, case k:
 *        u32 receive's answer, u32 the event source's low word,
 *        u32 data2 high (SPU_NPC), u32 data2 low (cause),
 *        u32 data3 high, u32 data3 low,
 *        u32 terminate's answer, u32 join's answer, u32 join cause,
 *        u32 join status, u32 disconnect's answer, u32 destroy's answer,
 *        u32 the SPU's EXIT_DONE when it finished the command, else 0,
 *        u32 the command the SPU reported, u32 the first word of the
 *        SPU's local-store line, u32 the line's first word afterwards
 *        (the PPU reads it), u32 the event source's high word,
 *        u32 the line's address, u32 the atomic status the SPU reported
 */

#include <string.h>

#include <sys/process.h>
#include <sys/spu.h>
#include <sys/event_queue.h>
#include <lv2/spu.h>

#include "cgov_out.h"
#include "cgov_spu_load.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define CASE_COUNT 9
#define HEADER 96
#define RECORD 76
#define RESULT_BYTES (HEADER + RECORD * CASE_COUNT)
#define EVENT_EXCEPTION 2
#define RECEIVE_USEC 1000000ull
#define TERMINATE_STATUS 0x7E57
#define PROGRESS 0x8000u
#define TEXT_BASE 0x10000u

/* 0 putllc, 1 putlluc, 2 putqlluc, 3 getllar. */
static const unsigned int COMMAND[CASE_COUNT] = { 0, 1, 0, 1, 2, 0, 1, 2, 3 };
/* 0 the uninitialized data, 1 the PPU data, 2 the plain read-only data. */
static const unsigned int PLACE[CASE_COUNT] = { 0, 0, 1, 1, 1, 2, 2, 2, 2 };

static unsigned char results[RESULT_BYTES] __attribute__((aligned(128)));
static volatile unsigned int bss_line[32] __attribute__((aligned(128)));
static volatile unsigned int report[4] __attribute__((aligned(128)));
static volatile unsigned int data_line[32]
    __attribute__((aligned(128), section(".ppu_data"))) = {
    0x5EED0003u, 0x5EED0003u,
};
static const unsigned int ro_line[32]
    __attribute__((aligned(128), section(".plain_rodata"))) = {
    0x5EED0008u, 0x5EED0008u,
};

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
    unsigned int k, h;
    sys_event_queue_t queue;
    sys_event_queue_attr_t qattr;
    const volatile unsigned char *elf =
        (const volatile unsigned char *)(unsigned long)TEXT_BASE;
    unsigned int phoff = *(const volatile unsigned int *)(elf + 36);
    unsigned int target[3];
    volatile unsigned int *word[3];

    memset(results, 0, sizeof(results));
    put_u32(8, CASE_COUNT);
    for (h = 0; h < 5; h++) {
        const volatile unsigned char *ph = elf + phoff + 56 * h;
        put_u32(16 + 16 * h, *(const volatile unsigned int *)(ph + 4));
        put_u32(20 + 16 * h, *(const volatile unsigned int *)(ph + 20));
        put_u32(24 + 16 * h, *(const volatile unsigned int *)(ph + 44));
        put_u32(28 + 16 * h, *(const volatile unsigned int *)ph);
    }

    target[0] = (unsigned int)(unsigned long)bss_line;
    target[1] = (unsigned int)(unsigned long)data_line;
    target[2] = (unsigned int)(unsigned long)ro_line;
    word[0] = bss_line;
    word[1] = data_line;
    word[2] = (volatile unsigned int *)(unsigned long)ro_line;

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
        unsigned int at = HEADER + RECORD * k;
        sys_spu_group_t group;
        sys_spu_thread_t thread;
        sys_event_t event;
        unsigned int cause = 0xFFFFFFFF, status = 0xFFFFFFFF;

        memset((void *)report, 0, sizeof(report));
        bss_line[0] = 0x5EED0000u;
        data_line[0] = 0x5EED0003u;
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
        thrargs.arg1 = (u64)target[PLACE[k]];
        /* The SPU start file passes main only arg0 to arg2, so the
         * report address rides in arg2's high word. */
        thrargs.arg2 = (u64)(unsigned long)report << 32 | COMMAND[k];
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
        put_u32(at + 60, word[PLACE[k]][0]);
        put_u32(at + 68, target[PLACE[k]]);
        put_u32(at + 72, report[3]);
    }

    put_u32(4, (unsigned int)sysEventQueueDestroy(queue, SYS_EVENT_QUEUE_FORCE_DESTROY));
    cgov_write_frame(results, RESULT_BYTES);
    sysSpuImageClose(&image);
    return 0;
}
