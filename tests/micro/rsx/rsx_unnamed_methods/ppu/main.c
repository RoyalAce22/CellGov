/* PPU program: sends the RSX the 39 3D methods that no public source
 * explains, each with the argument that the console's own shell sends, and
 * looks for a change in the memory that a program can read. It brings up an
 * RSX context through libgcm and writes the commands by hand behind
 * libgcm's own.
 *
 * Case 0 sends no method. Case N sends method N of the table. Each case
 * ends with a reference write, which the program waits for. The program
 * then compares two areas with their words before the case:
 *   the labels, the notifiers and the reports of the context, 0x9400 bytes
 *   the half of the host memory that holds no command, 0x80000 bytes
 *
 * No case waits on a semaphore, and none selects a semaphore object. The
 * program writes its frame after each case, so the file shows the last case
 * that ended.
 *
 * Payload (big-endian u32 words):
 *   0  rsxInit rc
 *   1  the cases that ended
 *   2  the cases that timed out; the first one ends the run
 *   3  0
 *   4 + 4 * case, four words:
 *      the method; its argument; the changed words of the context's area;
 *      the changed words of the host memory
 */

#include <sys/memory.h>
#include <sys/process.h>
#include <sys/systime.h>
#include <sys/tty.h>
#include <rsx/gcm_sys.h>
#include <rsx/rsx.h>

#include "cgov_out.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define HOST_SIZE (1024 * 1024)
#define CMD_SIZE  0x80000
#define MAX_POLLS 1000000u

#define SET_REFERENCE 0x0050

#define METHODS 39
#define CASES   (METHODS + 1)
#define HEAD    4
#define WORDS   (HEAD + 4 * CASES)

#define AREA_WORDS (0x9400 / 4)
#define HOST_WORDS ((HOST_SIZE - CMD_SIZE) / 4)

static const u32 targets[7][2] = {
    { 0x0224, 0x80 }, { 0x0228, 0x100 }, { 0x0230, 0 }, { 0x0240, 0xFFFF },
    { 0x0244, 0 }, { 0x0248, 0 }, { 0x024C, 0 },
};

static const u32 weights[16] = {
    0x9AABAA98, 0x66666789, 0x98766666, 0x89AABAA9,
    0x99999999, 0x88888889, 0x98888888, 0x99999999,
    0x56676654, 0x33333345, 0x54333333, 0x45667665,
    0xAABBBA99, 0x66667899, 0x99876666, 0x99ABBBAA,
};

static unsigned int result[WORDS] __attribute__((aligned(128)));
static u32 before[AREA_WORDS];
static gcmContextData *context;
static gcmControlRegister *control;
static volatile u32 *area;
static volatile u32 *host;
static volatile u32 *next;
static u32 next_offset;

static void method(u32 number, u32 argument)
{
    *next++ = (1u << 18) | number;
    *next++ = argument;
    next_offset += 8;
}

static u32 pattern(u32 index)
{
    return 0xA5000000u ^ (index * 0x01000193u);
}

static void row(unsigned int index, u32 *number, u32 *argument)
{
    if (index < 7) {
        *number = targets[index][0];
        *argument = targets[index][1];
        return;
    }
    index -= 7;
    *number = 0x0400 + 4 * index;
    *argument = index < 16 ? 0x7421 : weights[index - 16];
}

/* Runs one case. Nonzero when it timed out. */
static int run(unsigned int number)
{
    unsigned int *out = &result[HEAD + 4 * number];
    u32 mark = 0x30000 + number;
    unsigned int i;

    for (i = 0; i < AREA_WORDS; i++)
        before[i] = area[i];
    if (number > 0) {
        u32 at, argument;
        row(number - 1, &at, &argument);
        out[0] = at;
        out[1] = argument;
        method(at, argument);
    }
    method(SET_REFERENCE, mark);

    __asm__ volatile("sync" : : : "memory");
    control->put = next_offset;
    for (i = 0; control->ref != mark; i++) {
        if (i == MAX_POLLS)
            return 1;
    }
    /* A write of the method can land after the reference. */
    sysUsleep(1000);

    for (i = 0; i < AREA_WORDS; i++)
        out[2] += area[i] != before[i];
    for (i = 0; i < HOST_WORDS; i++)
        out[3] += host[i] != pattern(i);
    return 0;
}

int main(void)
{
    sys_mem_addr_t base = 0;
    unsigned int number, i;
    s32 rc;

    if (sysMemoryAllocate(HOST_SIZE, SYS_MEMORY_PAGE_SIZE_1M, &base) != 0) {
        result[0] = 0xFFFFFFFFu;
        cgov_write_frame(result, sizeof(result));
        return 1;
    }
    rc = rsxInit(&context, CMD_SIZE, HOST_SIZE, (void *)(unsigned long)base);
    result[0] = (unsigned int)rc;
    if (rc != 0) {
        cgov_write_frame(result, sizeof(result));
        return 1;
    }
    control = gcmGetControlRegister();
    area = gcmGetLabelAddress(0);
    host = (volatile u32 *)(unsigned long)(base + CMD_SIZE);
    for (i = 0; i < HOST_WORDS; i++)
        host[i] = pattern(i);
    next = (volatile u32 *)context->current;
    rsxAddressToOffset((void *)next, &next_offset);

    for (number = 0; number < CASES; number++) {
        if (run(number)) {
            result[2]++;
            break;
        }
        result[1]++;
        cgov_write_frame(result, sizeof(result));
    }
    cgov_write_frame(result, sizeof(result));
    return 0;
}
