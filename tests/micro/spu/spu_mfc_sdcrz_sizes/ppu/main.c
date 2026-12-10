/* PPU program: SPU sdcrz commands of several address offsets and sizes
 * in a writable buffer, to see which bytes the console zeroes for a
 * range that is not one whole 128-byte block.
 *
 * Let B be the address of a 512-byte buffer of the program's
 * uninitialized data (which carries both SPU flags), aligned to a
 * 128-byte block. The probe runs the spu_mfc_sdcrz_sizes SPU program
 * once per case, each in a fresh one-thread group whose exception event
 * goes to one PPU event queue, and records what the kernel and the SPU
 * report and which quadwords of the buffer read zero afterwards.
 *
 * Cases (the sdcrz's offset from B and size):
 *   0  128, 128: one whole block, the reference
 *   1  144, 32: 16 bytes into a block, as the read-only probe's case 2
 *   2  128, 32: a block's first 32 bytes
 *   3  128, 64: a block's first half
 *   4  192, 64: a block's second half
 *   5  144, 128: a block's size, 16 bytes into the block
 *   6  128, 256: two whole blocks
 *   7  144, 256: two blocks' size, 16 bytes into the first
 *   8  128, 16: one quadword
 *   9  128, 192: a block and a half
 *  10  240, 32: 16 bytes each side of a block boundary
 *  11  128, 0: no bytes
 * Before each case the PPU fills the buffer with the words
 * 0x5A000000 + index, clears the SPU report and writes a progress frame.
 * A run that stops inside a case leaves that frame.
 *
 * Per case: create the group and its thread, connect the queue to the
 * group's exception event, start the group, receive one event (1 s
 * timeout), terminate the group, join it, disconnect the event and
 * destroy the group. A case whose command completes sends no event: its
 * receive times out and its group has already ended when the PPU
 * terminates it.
 *
 * Result frame (16 + 48 * CASE_COUNT bytes, big-endian):
 *   +0   u32 failed step (case << 8 | step, 0 = none; 0x8000 | case for
 *        a progress frame), u32 the failed step's return code, or the
 *        queue destroy's answer when no step failed, u32 CASE_COUNT,
 *        u32 B
 *   +16 + 48k, case k:
 *        u32 receive's answer, u32 data2 low (cause),
 *        u32 data3 high, u32 data3 low (MFC_DAR),
 *        u32 join's answer, u32 join cause,
 *        u32 the SPU's EXIT_DONE when it finished the command, else 0,
 *        u32 the size the SPU reported,
 *        u32 the sdcrz's address, u32 the sdcrz's size,
 *        u32 the zeroed mask: bit q (q = 0 to 31) is set when all four
 *        words of quadword q of the buffer read zero,
 *        u32 the changed mask: bit q is set when any word of quadword q
 *        differs from its fill
 */

#include <string.h>

#include <sys/process.h>
#include <sys/spu.h>
#include <sys/event_queue.h>
#include <lv2/spu.h>

#include "cgov_out.h"
#include "cgov_spu_load.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define CASE_COUNT 12
#define RECORD 48
#define RESULT_BYTES (16 + RECORD * CASE_COUNT)
#define EVENT_EXCEPTION 2
#define RECEIVE_USEC 1000000ull
#define TERMINATE_STATUS 0x7E57
#define PROGRESS 0x8000u
#define WORDS 128

static unsigned char results[RESULT_BYTES] __attribute__((aligned(128)));
/* Uninitialized, so it lies in the segment that carries both SPU flags. */
static volatile unsigned int buffer[WORDS] __attribute__((aligned(128)));
static const unsigned int OFFSET[CASE_COUNT] = {
    128, 144, 128, 128, 192, 144, 128, 144, 128, 128, 240, 128,
};
static const unsigned int SIZE[CASE_COUNT] = {
    128, 32, 32, 64, 64, 128, 256, 256, 16, 192, 32, 0,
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
    unsigned int base = (unsigned int)(unsigned long)buffer;
    unsigned int i;

    memset(results, 0, sizeof(results));
    put_u32(8, CASE_COUNT);
    put_u32(12, base);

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
        unsigned int target = base + OFFSET[k];
        unsigned int zeroed = 0, changed = 0, q;
        sys_spu_group_t group;
        sys_spu_thread_t thread;
        sys_event_t event;
        unsigned int cause = 0xFFFFFFFF, status = 0xFFFFFFFF;

        for (i = 0; i < WORDS; i++)
            buffer[i] = 0x5A000000u + i;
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
                if (v != 0x5A000000u + 4 * q + w)
                    any_changed = 1;
            }
            if (all_zero)
                zeroed |= 1u << q;
            if (any_changed)
                changed |= 1u << q;
        }

        put_u32(at + 24, report[0]);
        put_u32(at + 28, report[1]);
        put_u32(at + 32, target);
        put_u32(at + 36, SIZE[k]);
        put_u32(at + 40, zeroed);
        put_u32(at + 44, changed);
    }

    put_u32(4, (unsigned int)sysEventQueueDestroy(queue, SYS_EVENT_QUEUE_FORCE_DESTROY));
    cgov_write_frame(results, RESULT_BYTES);
    sysSpuImageClose(&image);
    return 0;
}
