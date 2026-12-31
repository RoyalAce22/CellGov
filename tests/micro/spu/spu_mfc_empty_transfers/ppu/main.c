/* PPU program: SPU transfers of size 0, and sdcrz commands of less than
 * one block, whose effective address is on an unmapped page or past the
 * effective-address limit, to see whether the console raises the
 * exception that a transfer of 16 bytes raises there.
 *
 * Let B be the address of a 128-byte buffer of the program's
 * uninitialized data (which carries both SPU flags). Let P be
 * 0x10F00000, a page that the program does not map, in the 256 MB
 * effective segment of the uninitialized data: a get there raises the
 * storage exception in the spu_mfc_segment_edges capture. Let A be
 * 0x40000010000: EAH 0x400, past the effective-address limit. Let N be
 * the first byte of the page after the last 64 KiB page that holds the
 * uninitialized data. The program does not map N either, and case 19
 * shows whether another program does. The PPU reads the program's own
 * program headers for the uninitialized data's end. The probe runs the
 * spu_mfc_empty_transfers SPU program once per case, each in a fresh
 * one-thread group whose exception event goes to one PPU event queue.
 *
 * Cases (the command, its size and its address):
 *   0   get, 0 bytes, P
 *   1   get, 0 bytes, A
 *   2   put, 0 bytes, P
 *   3   put, 0 bytes, A
 *   4   getl, one element of 0 bytes, P
 *   5   getl, one element of 0 bytes, A
 *   6   putl, one element of 0 bytes, P
 *   7   putl, one element of 0 bytes, A
 *   8   getl, three elements: 16 bytes at B, 0 bytes at P, 16 bytes at
 *       B + 16
 *   9   putl, the same three elements
 *  10   getl, no elements, EAH 0x400
 *  11   putl, no elements, EAH 0x400
 *  12   sdcrz, 16 bytes, P
 *  13   sdcrz, 127 bytes, P
 *  14   get, 16 bytes, P: the reference
 *  15   put, 16 bytes, A
 *  16   getl, one element of 16 bytes, P
 *  17   putl, one element of 16 bytes, A
 *  18   sdcrz, 128 bytes, P
 *  19   get, 16 bytes, N
 * Before each case the PPU fills the buffer with the words
 * 0x5A000000 + index, clears the SPU report and writes a progress
 * frame. A run that stops inside a case leaves that frame.
 *
 * Per case: create the group and its thread, connect the queue to the
 * group's exception event, start the group, receive one event (1 s
 * timeout), terminate the group, join it, disconnect the event and
 * destroy the group. A case whose command completes sends no event: its
 * receive times out and its group has already ended when the PPU
 * terminates it.
 *
 * Result frame (32 + 64 * CASE_COUNT bytes, big-endian):
 *   +0   u32 failed step (case << 8 | step, 0 = none; 0x8000 | case for
 *        a progress frame), u32 the failed step's return code, or the
 *        queue destroy's answer when no step failed, u32 CASE_COUNT,
 *        u32 B, u32 N, 12 zero bytes
 *   +32 + 64k, case k:
 *        u32 receive's answer, u32 data2 high, u32 data2 low (cause),
 *        u32 data3 high, u32 data3 low (MFC_DAR),
 *        u32 join's answer, u32 join cause, u32 join status,
 *        u32 the SPU's EXIT_DONE when it finished the command, else 0,
 *        u32 the control word the SPU reported,
 *        u32 word 0 and u32 word 4 of the SPU's local-store data,
 *        u32 the address's EAH, u32 its EAL, u32 the control word sent,
 *        u32 the buffer's changed mask: bit q (q = 0 to 7) is set when
 *        any word of quadword q differs from its fill
 */

#include <string.h>

#include <sys/process.h>
#include <sys/spu.h>
#include <sys/event_queue.h>
#include <lv2/spu.h>

#include "cgov_out.h"
#include "cgov_spu_load.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define CASE_COUNT 20
#define HEADER 32
#define RECORD 64
#define RESULT_BYTES (HEADER + RECORD * CASE_COUNT)
#define EVENT_EXCEPTION 2
#define RECEIVE_USEC 1000000ull
#define TERMINATE_STATUS 0x7E57
#define PROGRESS 0x8000u
#define WORDS 32
#define BUFFER_FILL 0x5A000000u

#define PUT 0x20u
#define PUTL 0x24u
#define GET 0x40u
#define GETL 0x44u
#define SDCRZ 0x89u

/* The address of a case. */
#define UNMAPPED 0
#define PAST_LIMIT 1
#define NEXT_PAGE 2
#define UNMAPPED_EA 0x10F00000ull
#define PAST_LIMIT_EA 0x0000040000010000ull

/* The forms of the SPU program's control word. */
#define SINGLE 0u
#define ONE_ELEMENT 1u
#define THREE_ELEMENTS 2u
#define NO_ELEMENTS 3u

#define CONTROL(form, size, command) ((form) << 16 | (size) << 8 | (command))

/* The SPU program finds the buffer 128 bytes after the report. */
struct shared {
    unsigned int report[WORDS];
    unsigned int buffer[WORDS];
};

struct probe_case {
    unsigned int where;
    unsigned int control;
};

static unsigned char results[RESULT_BYTES] __attribute__((aligned(128)));
/* Uninitialized, so it lies in the segment that carries both SPU flags. */
static volatile struct shared shared __attribute__((aligned(128)));
static const unsigned int PAGE_64K = 0x10000u;
static const unsigned int TEXT_BASE = 0x10000u;
static const struct probe_case CASES[CASE_COUNT] = {
    { UNMAPPED, CONTROL(SINGLE, 0, GET) },
    { PAST_LIMIT, CONTROL(SINGLE, 0, GET) },
    { UNMAPPED, CONTROL(SINGLE, 0, PUT) },
    { PAST_LIMIT, CONTROL(SINGLE, 0, PUT) },
    { UNMAPPED, CONTROL(ONE_ELEMENT, 0, GETL) },
    { PAST_LIMIT, CONTROL(ONE_ELEMENT, 0, GETL) },
    { UNMAPPED, CONTROL(ONE_ELEMENT, 0, PUTL) },
    { PAST_LIMIT, CONTROL(ONE_ELEMENT, 0, PUTL) },
    { UNMAPPED, CONTROL(THREE_ELEMENTS, 0, GETL) },
    { UNMAPPED, CONTROL(THREE_ELEMENTS, 0, PUTL) },
    { PAST_LIMIT, CONTROL(NO_ELEMENTS, 0, GETL) },
    { PAST_LIMIT, CONTROL(NO_ELEMENTS, 0, PUTL) },
    { UNMAPPED, CONTROL(SINGLE, 16, SDCRZ) },
    { UNMAPPED, CONTROL(SINGLE, 127, SDCRZ) },
    { UNMAPPED, CONTROL(SINGLE, 16, GET) },
    { PAST_LIMIT, CONTROL(SINGLE, 16, PUT) },
    { UNMAPPED, CONTROL(ONE_ELEMENT, 16, GETL) },
    { PAST_LIMIT, CONTROL(ONE_ELEMENT, 16, PUTL) },
    { UNMAPPED, CONTROL(SINGLE, 128, SDCRZ) },
    { NEXT_PAGE, CONTROL(SINGLE, 16, GET) },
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
    unsigned int k;
    sys_event_queue_t queue;
    sys_event_queue_attr_t qattr;
    const volatile unsigned char *elf =
        (const volatile unsigned char *)(unsigned long)TEXT_BASE;
    unsigned int phoff = *(const volatile unsigned int *)(elf + 36);
    /* Program header 3 holds the uninitialized data. */
    const volatile unsigned char *ph = elf + phoff + 56 * 3;
    unsigned int bss_at = *(const volatile unsigned int *)(ph + 20);
    unsigned int bss_end = bss_at + *(const volatile unsigned int *)(ph + 44);
    unsigned int next = (bss_end + PAGE_64K - 1) & ~(PAGE_64K - 1);
    unsigned int base = (unsigned int)(unsigned long)shared.buffer;
    unsigned int i;

    memset(results, 0, sizeof(results));
    put_u32(8, CASE_COUNT);
    put_u32(12, base);
    put_u32(16, next);

    /* The buffer must lie in the segment whose end gives the page, and
     * that page must lie below the unmapped one. */
    if (base < bss_at || base + 4 * WORDS > bss_end || next >= UNMAPPED_EA)
        return fail(3, (int)base);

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
        unsigned int control = CASES[k].control;
        unsigned long long target = CASES[k].where == PAST_LIMIT ? PAST_LIMIT_EA
                                  : CASES[k].where == NEXT_PAGE  ? next
                                                                 : UNMAPPED_EA;
        unsigned int changed = 0;
        sys_spu_group_t group;
        sys_spu_thread_t thread;
        sys_event_t event;
        unsigned int cause = 0xFFFFFFFF, status = 0xFFFFFFFF;

        for (i = 0; i < WORDS; i++) {
            shared.report[i] = 0;
            shared.buffer[i] = BUFFER_FILL + i;
        }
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
        thrargs.arg2 = (u64)(unsigned long)shared.report << 32 | control;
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
        put_u32(at + 4, (unsigned int)(event.data_2 >> 32));
        put_u32(at + 8, (unsigned int)event.data_2);
        put_u32(at + 12, (unsigned int)(event.data_3 >> 32));
        put_u32(at + 16, (unsigned int)event.data_3);

        sysSpuThreadGroupTerminate(group, TERMINATE_STATUS);
        put_u32(at + 20, (unsigned int)sysSpuThreadGroupJoin(group, &cause, &status));
        put_u32(at + 24, cause);
        put_u32(at + 28, status);
        sysSpuThreadGroupDisconnectEvent(group, EVENT_EXCEPTION);
        sysSpuThreadGroupDestroy(group);

        for (i = 0; i < WORDS; i++)
            if (shared.buffer[i] != BUFFER_FILL + i)
                changed |= 1u << (i / 4);

        for (i = 0; i < 4; i++)
            put_u32(at + 32 + 4 * i, shared.report[i]);
        put_u32(at + 48, (unsigned int)(target >> 32));
        put_u32(at + 52, (unsigned int)target);
        put_u32(at + 56, control);
        put_u32(at + 60, changed);
    }

    put_u32(4, (unsigned int)sysEventQueueDestroy(queue, SYS_EVENT_QUEUE_FORCE_DESTROY));
    cgov_write_frame(results, RESULT_BYTES);
    sysSpuImageClose(&image);
    return 0;
}
