/* PPU program: run the spu_decrementer_start SPU program in five groups
 * of six threads, one group after another.
 *
 * Result frame (1056 bytes, big-endian):
 *   +0    five groups of six 32-byte thread records; the SPU program's
 *         header comment has the record. Each group leaves its SPEs for
 *         the next one as LEAVE[] says.
 *   +960  five groups' time bases: a u64 before the group's start and a
 *         u64 after its join
 *   +1040 u32 the failed step and its code in the low byte (0 = none)
 *   +1044 u32 the group that failed
 *   +1048 u32 0x44454353 when every group ran
 *   +1052 u32 0
 */

#include <string.h>

#include <sys/process.h>
#include <sys/spu.h>
#include <lv2/spu.h>
#include <sys/tty.h>

#include "cgov_out.h"
#include "cgov_ppu.h"
#include "cgov_spu_load.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define GROUPS       5
#define THREADS      6
#define RECORD_BYTES 32
#define TIMES_AT     (GROUPS * THREADS * RECORD_BYTES)
#define STATUS_AT    (TIMES_AT + 16 * GROUPS)
#define RESULT_BYTES (STATUS_AT + 16)
#define DONE         0x44454353u

/* What each group leaves: a pending Tm, an odd count, a stopped count,
 * a pending Tm again, and nothing that a group reads. */
static const unsigned int LEAVE[GROUPS] = { 0, 1, 2, 0, 1 };

static unsigned char results[RESULT_BYTES] __attribute__((aligned(128)));

static void put_u32(unsigned int at, unsigned int value)
{
    int i;
    for (i = 0; i < 4; i++)
        results[at + i] = (unsigned char)(value >> (24 - 8 * i));
}

static void put_u64(unsigned int at, unsigned long long value)
{
    put_u32(at, (unsigned int)(value >> 32));
    put_u32(at + 4, (unsigned int)value);
}

static const char SPU_ELF_PATH[] = "/app_home/spu_main.elf";

/* Runs group g; returns 0 or the failed step and its code. */
static unsigned int run_group(unsigned int g, sysSpuImage *image)
{
    sys_spu_group_t group;
    sys_spu_thread_t thread;
    sysSpuThreadGroupAttribute grpattr;
    sysSpuThreadAttribute thrattr;
    sysSpuThreadArgument thrargs;
    unsigned int cause, status;
    unsigned int i;
    int ret;

    memset(&grpattr, 0, sizeof(grpattr));
    grpattr.nsize = 9;
    grpattr.name = "test_grp";
    ret = sysSpuThreadGroupCreate(&group, THREADS, 100, &grpattr);
    if (ret != 0)
        return 2u << 8 | ((unsigned int)ret & 0xFF);

    for (i = 0; i < THREADS; i++) {
        memset(&thrattr, 0, sizeof(thrattr));
        thrattr.nsize = 9;
        thrattr.name = "test_spu";
        memset(&thrargs, 0, sizeof(thrargs));
        thrargs.arg0 = LEAVE[g];
        thrargs.arg1 = (u64)(unsigned long)
            (results + (g * THREADS + i) * RECORD_BYTES);
        ret = sysSpuThreadInitialize(&thread, group, i, image, &thrattr,
                                     &thrargs);
        if (ret != 0)
            return 3u << 8 | ((unsigned int)ret & 0xFF);
    }

    put_u64(TIMES_AT + 16 * g, timebase());
    ret = sysSpuThreadGroupStart(group);
    if (ret != 0)
        return 4u << 8 | ((unsigned int)ret & 0xFF);
    ret = sysSpuThreadGroupJoin(group, &cause, &status);
    if (ret != 0)
        return 5u << 8 | ((unsigned int)ret & 0xFF);
    put_u64(TIMES_AT + 16 * g + 8, timebase());

    ret = sysSpuThreadGroupDestroy(group);
    if (ret != 0)
        return 6u << 8 | ((unsigned int)ret & 0xFF);
    return 0;
}

int main(void)
{
    sysSpuImage image;
    unsigned int failed;
    unsigned int g;
    int ret;

    memset(results, 0xEE, sizeof(results));
    memset(results + STATUS_AT, 0, 16);

    ret = CGOV_SPU_IMAGE_OPEN(&image, SPU_ELF_PATH);
    if (ret != 0) {
        put_u32(STATUS_AT, 1u << 8 | ((unsigned int)ret & 0xFF));
        cgov_write_frame(results, RESULT_BYTES);
        return 1;
    }
    for (g = 0; g < GROUPS; g++) {
        failed = run_group(g, &image);
        if (failed != 0) {
            put_u32(STATUS_AT, failed);
            put_u32(STATUS_AT + 4, g);
            cgov_write_frame(results, RESULT_BYTES);
            return (int)(failed >> 8);
        }
    }
    put_u32(STATUS_AT + 8, DONE);
    cgov_write_frame(results, RESULT_BYTES);
    sysSpuImageClose(&image);
    return 0;
}
