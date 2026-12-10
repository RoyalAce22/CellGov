/* PPU program: run the spu_double_fused_add SPU program and report its
 * RESULT_BYTES-byte result as one result frame.
 *
 * 1. Load the SPU image.
 * 2. Create a one-thread group, passing the result buffer's EA.
 * 3. Initialize the one thread.
 * 4. Start the group.
 * 5. Join the group.
 * 6. Destroy the group.
 * 7. Close the image.
 * Then write the buffer the SPU DMA'd back.
 *
 * Each step records its own return code in the header, and the first
 * step that failed and that step's return code go in the first two
 * words. A step that never ran, because an earlier one failed, leaves
 * its word zero; the record area and the SPU's own header words keep
 * the 0xEE poison, so a missing DMA is visible.
 *
 * Result layout (big-endian words):
 *   0     the first step that failed, 0 when none did
 *   1     that step's return code
 *   2     the record size in bytes
 *   3     the record count the SPU program's table holds
 *   4..10 the return code of steps 1 to 7
 *   11    the group's join cause
 *   12    the group's join status
 *   13..15 zero
 *   16    the record count the SPU program wrote
 *   17    the record size it used
 *   18    1 when it ran its whole table, 2 when its count came out
 *         wrong
 *   19..31 zero
 *   32..  the records, 80 bytes each: the instruction word, the case
 *         index, the tag, 0, then RA, RB, the RT input and the
 *         result quadword
 */

#include <string.h>

#include <sys/process.h>
#include <sys/spu.h>
#include <lv2/spu.h>
#include <sys/tty.h>

#include "cgov_out.h"
#include "cgov_spu_load.h"

SYS_PROCESS_PARAM(1001, 0x10000)

/* Matches the SPU program: 128 header bytes and 2310 records of 80. */
#define CASES 2310
#define REC_BYTES 80
#define RESULT_BYTES (128 + CASES * REC_BYTES)

static unsigned int results[RESULT_BYTES / 4] __attribute__((aligned(128)));

static unsigned int fail_step;
static unsigned int fail_rc;

static void step(unsigned int n, int rc)
{
    results[3 + n] = (unsigned int)rc;
    if (rc != 0 && fail_step == 0) {
        fail_step = n;
        fail_rc = (unsigned int)rc;
    }
}

static const char SPU_ELF_PATH[] = "/app_home/spu_main.elf";

int main(void)
{
    int ret;
    sysSpuImage image;
    sys_spu_group_t group;
    sys_spu_thread_t thread;
    sysSpuThreadGroupAttribute grpattr;
    sysSpuThreadAttribute thrattr;
    sysSpuThreadArgument thrargs;
    unsigned int cause = 0, status = 0;

    /* Poison the buffer so a missing DMA is visible, then clear the
     * header words this program owns. */
    memset(results, 0xEE, sizeof(results));
    memset(results, 0, 64);

    ret = CGOV_SPU_IMAGE_OPEN(&image, SPU_ELF_PATH);
    step(1, ret);
    if (ret == 0) {
        memset(&grpattr, 0, sizeof(grpattr));
        grpattr.nsize = 9;
        grpattr.name = "test_grp";
        ret = sysSpuThreadGroupCreate(&group, 1, 100, &grpattr);
        step(2, ret);
        if (ret == 0) {
            memset(&thrattr, 0, sizeof(thrattr));
            thrattr.nsize = 9;
            thrattr.name = "test_spu";
            memset(&thrargs, 0, sizeof(thrargs));
            thrargs.arg1 = (u64)(unsigned long)results;
            ret = sysSpuThreadInitialize(&thread, group, 0, &image,
                                         &thrattr, &thrargs);
            step(3, ret);
            if (ret == 0) {
                ret = sysSpuThreadGroupStart(group);
                step(4, ret);
                if (ret == 0) {
                    ret = sysSpuThreadGroupJoin(group, &cause, &status);
                    step(5, ret);
                    results[11] = cause;
                    results[12] = status;
                }
            }
            step(6, sysSpuThreadGroupDestroy(group));
        }
        step(7, sysSpuImageClose(&image));
    }

    results[0] = fail_step;
    results[1] = fail_rc;
    results[2] = REC_BYTES;
    results[3] = CASES;

    cgov_write_frame(results, RESULT_BYTES);
    return (int)fail_step;
}
