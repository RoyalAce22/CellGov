/* PPU program: SPU sdcrz commands whose size is not a multiple of 16
 * bytes, and sdcrz commands of less than one block (and of one block)
 * at an unmapped page and past the effective-address limit, to see
 * whether the console refuses them or completes them as zero-length
 * transfers.
 *
 * Let B be the address of a 512-byte buffer of the program's
 * uninitialized data (which carries both SPU flags), aligned to a
 * 128-byte block. Let P be the first byte of the page after the last
 * 64 KiB page that holds the uninitialized data, which the program does
 * not map, and L = P - 128 the last line of that last page. The PPU
 * reads the program's own program headers for the uninitialized data's
 * end. The probe runs the spu_mfc_sdcrz_edges SPU program once per
 * case, each in a fresh one-thread group whose exception event goes to
 * one PPU event queue, and records what the kernel and the SPU report
 * and which quadwords of the buffer and the line read zero afterwards.
 *
 * Cases (the sdcrz's address and size):
 *   0   B + 128, 1
 *   1   B + 128, 8
 *   2   B + 128, 17
 *   3   B + 128, 129
 *   4   B + 128, 255
 *   5   B + 128, 271
 *   6   B + 144, 143
 *   7   B + 128, 3
 *   8   L, 128: the last line of the mapped page, the reference
 *   9   P, 16
 *  10   P, 127
 *  11   P, 128: a whole block on the unmapped page
 *  12   0x40000010000, 16: EAH 0x400, past the effective-address limit
 *  13   0x40000010000, 127
 *  14   0x40000010000, 128
 * Before each case the PPU fills the buffer with the words
 * 0x5A000000 + index and the line at L with the words
 * 0x7A110000 + index, clears the SPU report and writes a progress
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
 *        u32 B, u32 L, u32 P, 8 zero bytes
 *   +32 + 64k, case k:
 *        u32 receive's answer, u32 data2 low (cause),
 *        u32 data3 high, u32 data3 low (MFC_DAR),
 *        u32 join's answer, u32 join cause,
 *        u32 the SPU's EXIT_DONE when it finished the command, else 0,
 *        u32 the size the SPU reported,
 *        u32 the sdcrz's EAH, u32 its EAL, u32 its size,
 *        u32 the buffer's zeroed mask: bit q (q = 0 to 31) is set when
 *        all four words of quadword q of the buffer read zero,
 *        u32 the buffer's changed mask: bit q is set when any word of
 *        quadword q differs from its fill,
 *        u32 the line's zeroed mask (bit q for q = 0 to 7),
 *        u32 the line's changed mask,
 *        u32 data2 high
 */

#include <string.h>

#include <sys/process.h>
#include <sys/spu.h>
#include <sys/event_queue.h>
#include <lv2/spu.h>

#include "cgov_out.h"
#include "cgov_spu_load.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define CASE_COUNT 15
#define HEADER 32
#define RECORD 64
#define RESULT_BYTES (HEADER + RECORD * CASE_COUNT)
#define EVENT_EXCEPTION 2
#define RECEIVE_USEC 1000000ull
#define TERMINATE_STATUS 0x7E57
#define PROGRESS 0x8000u
#define WORDS 128
#define LINE_WORDS 32
#define BUFFER_FILL 0x5A000000u
#define LINE_FILL 0x7A110000u

/* The address of a case: 0 an offset from B, 1 an offset from P, 2 the
 * 64-bit address in ABSOLUTE. */
#define FROM_BUFFER 0
#define FROM_PAGE 1
#define ABSOLUTE 2
#define ABSOLUTE_EA 0x0000040000010000ull

static unsigned char results[RESULT_BYTES] __attribute__((aligned(128)));
/* Uninitialized, so it lies in the segment that carries both SPU flags. */
static volatile unsigned int buffer[WORDS] __attribute__((aligned(128)));
static const unsigned int PAGE_64K = 0x10000u;
static const unsigned int TEXT_BASE = 0x10000u;
static const unsigned int LINE = 128u;
static const unsigned int FROM[CASE_COUNT] = {
    FROM_BUFFER, FROM_BUFFER, FROM_BUFFER, FROM_BUFFER, FROM_BUFFER,
    FROM_BUFFER, FROM_BUFFER, FROM_BUFFER,
    FROM_PAGE, FROM_PAGE, FROM_PAGE, FROM_PAGE,
    ABSOLUTE, ABSOLUTE, ABSOLUTE,
};
/* Bytes added to B or P (a wrapped negative for the line below P). */
static const unsigned int OFFSET[CASE_COUNT] = {
    128, 128, 128, 128, 128, 128, 144, 128,
    0xFFFFFF80u, 0, 0, 0,
    0, 0, 0,
};
static const unsigned int SIZE[CASE_COUNT] = {
    1, 8, 17, 129, 255, 271, 143, 3,
    128, 16, 127, 128,
    16, 127, 128,
};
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
    const volatile unsigned char *elf =
        (const volatile unsigned char *)(unsigned long)TEXT_BASE;
    unsigned int phoff = *(const volatile unsigned int *)(elf + 36);
    /* Program header 3 holds the uninitialized data. */
    const volatile unsigned char *ph = elf + phoff + 56 * 3;
    unsigned int bss_end = *(const volatile unsigned int *)(ph + 20)
                         + *(const volatile unsigned int *)(ph + 44);
    unsigned int page = (bss_end + PAGE_64K - 1) & ~(PAGE_64K - 1);
    unsigned int line_at = page - LINE;
    volatile unsigned int *below = (volatile unsigned int *)(unsigned long)line_at;
    unsigned int base = (unsigned int)(unsigned long)buffer;
    unsigned int i;

    memset(results, 0, sizeof(results));
    put_u32(8, CASE_COUNT);
    put_u32(12, base);
    put_u32(16, line_at);
    put_u32(20, page);

    /* The buffer must not share the last line of the page. */
    if (base + 4 * WORDS > line_at)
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
        unsigned long long target =
            FROM[k] == ABSOLUTE
                ? ABSOLUTE_EA
                : (unsigned long long)((FROM[k] == FROM_PAGE ? page : base) + OFFSET[k]);
        unsigned int zeroed = 0, changed = 0, line_zeroed = 0, line_changed = 0, q;
        sys_spu_group_t group;
        sys_spu_thread_t thread;
        sys_event_t event;
        unsigned int cause = 0xFFFFFFFF, status = 0xFFFFFFFF;

        for (i = 0; i < WORDS; i++)
            buffer[i] = BUFFER_FILL + i;
        for (i = 0; i < LINE_WORDS; i++)
            below[i] = LINE_FILL + i;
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
        put_u32(at + 4, (unsigned int)event.data_2);
        put_u32(at + 8, (unsigned int)(event.data_3 >> 32));
        put_u32(at + 12, (unsigned int)event.data_3);
        put_u32(at + 60, (unsigned int)(event.data_2 >> 32));

        sysSpuThreadGroupTerminate(group, TERMINATE_STATUS);
        put_u32(at + 16, (unsigned int)sysSpuThreadGroupJoin(group, &cause, &status));
        put_u32(at + 20, cause);
        sysSpuThreadGroupDisconnectEvent(group, EVENT_EXCEPTION);
        sysSpuThreadGroupDestroy(group);

        for (q = 0; q < WORDS / 4; q++) {
            unsigned int w, all_zero = 1, any_changed = 0;
            for (w = 0; w < 4; w++) {
                unsigned int v = buffer[4 * q + w];
                if (v != 0)
                    all_zero = 0;
                if (v != BUFFER_FILL + 4 * q + w)
                    any_changed = 1;
            }
            if (all_zero)
                zeroed |= 1u << q;
            if (any_changed)
                changed |= 1u << q;
        }
        for (q = 0; q < LINE_WORDS / 4; q++) {
            unsigned int w, all_zero = 1, any_changed = 0;
            for (w = 0; w < 4; w++) {
                unsigned int v = below[4 * q + w];
                if (v != 0)
                    all_zero = 0;
                if (v != LINE_FILL + 4 * q + w)
                    any_changed = 1;
            }
            if (all_zero)
                line_zeroed |= 1u << q;
            if (any_changed)
                line_changed |= 1u << q;
        }

        put_u32(at + 24, report[0]);
        put_u32(at + 28, report[1]);
        put_u32(at + 32, (unsigned int)(target >> 32));
        put_u32(at + 36, (unsigned int)target);
        put_u32(at + 40, SIZE[k]);
        put_u32(at + 44, zeroed);
        put_u32(at + 48, changed);
        put_u32(at + 52, line_zeroed);
        put_u32(at + 56, line_changed);
    }

    put_u32(4, (unsigned int)sysEventQueueDestroy(queue, SYS_EVENT_QUEUE_FORCE_DESTROY));
    cgov_write_frame(results, RESULT_BYTES);
    sysSpuImageClose(&image);
    return 0;
}
