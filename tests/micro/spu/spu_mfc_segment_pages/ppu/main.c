/* PPU program: SPU DMA commands on lines of the 64 KiB pages of the
 * program's text and PPU data segments, past each segment's end, to see
 * whether the MFC refuses the whole page of a segment with no SPU flags
 * or only the segment's own bytes.
 *
 * It runs the spu_mfc_segment_pages SPU program once per case, each in
 * a fresh one-thread group whose exception event goes to one PPU event
 * queue, and records what the kernel and the SPU report.
 *
 * The PSL1GHT link script places the program's segments as follows:
 *   text     program header 0, flags R X, no SPU flags, at 0x10000
 *   data     program header 1, flags RW, no SPU flags, at the next
 *            64 KiB page
 *   bss      the uninitialized data, flags RW with SPU read and write
 * The text segment's program header covers the ELF header, so the
 * program reads its own program headers at the text segment's start.
 *
 * Cases (the command, then the line):
 *   0  a put to a bss line, the reference
 *   1  a put to the text segment's page at offset 0xFF80
 *   2  a get of the same line
 *   3  a put to the data segment's page at offset 0xFF80
 *   4  a get of the same line
 * Both segments end below offset 0xFF80 of their first page; the frame
 * holds their extents.
 *
 * A put writes 0xA5A5A5A5 words; a get reads the line into the SPU.
 * Before each case the PPU clears the SPU report and writes a progress
 * frame. A run that stops inside a case leaves that frame.
 *
 * Per case: create the group and its thread, connect the queue to the
 * group's exception event, start the group, receive one event (1 s
 * timeout), terminate the group, join it, disconnect the event and
 * destroy the group. A case whose command completes sends no event: its
 * receive times out and its group has already ended when the PPU
 * terminates it.
 *
 * Result frame (48 + 72 * CASE_COUNT bytes, big-endian):
 *   +0   u32 failed step (case << 8 | step, 0 = none; 0x8000 | case for
 *        a progress frame), u32 the failed step's return code, or the
 *        queue destroy's answer when no step failed, u32 CASE_COUNT,
 *        u32 0
 *   +16  for program headers 0 and 1: u32 p_flags, u32 p_vaddr,
 *        u32 p_memsz, u32 p_type
 *   +48 + 72k, case k:
 *        u32 receive's answer, u32 the event source's low word,
 *        u32 data2 high (SPU_NPC), u32 data2 low (cause),
 *        u32 data3 high, u32 data3 low,
 *        u32 terminate's answer, u32 join's answer, u32 join cause,
 *        u32 join status, u32 disconnect's answer, u32 destroy's answer,
 *        u32 the SPU's EXIT_DONE when it finished the command, else 0,
 *        u32 the command the SPU reported, u32 the first word of the
 *        SPU's local-store line, u32 the line's first word afterwards
 *        (case 0 only; 0 for the others, whose lines the PPU does not
 *        read), u32 the event source's high word, u32 the line's address
 */

#include <string.h>

#include <sys/process.h>
#include <sys/spu.h>
#include <sys/event_queue.h>
#include <lv2/spu.h>

#include "cgov_out.h"
#include "cgov_spu_load.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define CASE_COUNT 5
#define HEADER 48
#define RECORD 72
#define RESULT_BYTES (HEADER + RECORD * CASE_COUNT)
#define EVENT_EXCEPTION 2
#define RECEIVE_USEC 1000000ull
#define TERMINATE_STATUS 0x7E57
#define PROGRESS 0x8000u
#define PAGE_64K 0x10000u
#define TEXT_BASE 0x10000u
#define PAGE_TAIL 0xFF80u

/* 0 a put, 1 a get. */
static const unsigned int COMMAND[CASE_COUNT] = { 0, 0, 1, 0, 1 };

static unsigned char results[RESULT_BYTES] __attribute__((aligned(128)));
static volatile unsigned int bss_line[32] __attribute__((aligned(128)));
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
    unsigned int k, h;
    sys_event_queue_t queue;
    sys_event_queue_attr_t qattr;
    const volatile unsigned char *elf =
        (const volatile unsigned char *)(unsigned long)TEXT_BASE;
    unsigned int phoff = *(const volatile unsigned int *)(elf + 36);
    unsigned int page[2];
    unsigned int target[CASE_COUNT];

    memset(results, 0, sizeof(results));
    put_u32(8, CASE_COUNT);
    for (h = 0; h < 2; h++) {
        const volatile unsigned char *ph = elf + phoff + 56 * h;
        unsigned int vaddr = *(const volatile unsigned int *)(ph + 20);
        put_u32(16 + 16 * h, *(const volatile unsigned int *)(ph + 4));
        put_u32(20 + 16 * h, vaddr);
        put_u32(24 + 16 * h, *(const volatile unsigned int *)(ph + 44));
        put_u32(28 + 16 * h, *(const volatile unsigned int *)ph);
        page[h] = vaddr & ~(PAGE_64K - 1);
    }

    target[0] = (unsigned int)(unsigned long)bss_line;
    target[1] = page[0] + PAGE_TAIL;
    target[2] = target[1];
    target[3] = page[1] + PAGE_TAIL;
    target[4] = target[3];
    bss_line[0] = 0x5EED0000u;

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
        thrargs.arg1 = (u64)target[k];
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
        if (k == 0)
            put_u32(at + 60, bss_line[0]);
        put_u32(at + 68, target[k]);
    }

    put_u32(4, (unsigned int)sysEventQueueDestroy(queue, SYS_EVENT_QUEUE_FORCE_DESTROY));
    cgov_write_frame(results, RESULT_BYTES);
    sysSpuImageClose(&image);
    return 0;
}
