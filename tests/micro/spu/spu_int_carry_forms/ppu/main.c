/* PPU program: run the spu_int_carry_forms SPU program and report its
 * RESULT_BYTES-byte result as one CGOV frame.
 *
 * 1. Load the SPU image.
 * 2. Create a one-thread group.
 * 3. Initialize the thread, passing the result buffer's EA.
 * 4. Start the group.
 * 5. Join it.
 * 6. Destroy the group.
 * 7. Close the image.
 *
 * Every step records its own return code in the payload header, which
 * also names the first step that failed and that step's return code. A
 * step that fails after the group exists still destroys it. The SPU
 * program's header comment has the payload layout.
 */

#include <string.h>

#include <sys/process.h>
#include <sys/spu.h>
#include <lv2/spu.h>
#include <sys/tty.h>

#include "cgov_out.h"
#include "cgov_spu_load.h"

#include "../spu/record.h"

SYS_PROCESS_PARAM(1001, 0x10000)

/* CASES matches CGOV_CASES in spu/cases.h, and the record size and the
 * payload header are spu/record.h's, so this buffer, the stride the SPU
 * program writes with and the manifest's result region are one size.
 *
 * The case count is: 2 x 144 register pairs and
 * 2 x 16 unsigned-edge pairs for cg and bg, then 4 x 3 x 144 pairs with
 * a carry or borrow input, 4 x 4 x 24 pairs with reserved bits set in
 * the RT input and 4 x 6 x 2 pairs the input bit decides. */
#define CASES        2480
#define RESULT_BYTES CGOV_RESULT_BYTES(CASES)

/* A frame is the 4 bytes CGOV, the payload length and the payload
 * (cgov_out.h), so the payload leaves room for that 8-byte head inside
 * the 300000-byte budget. */
_Static_assert(RESULT_BYTES + 8u <= 300000u,
               "the result frame must fit in 300000 bytes");

#define STEPS 7

static unsigned int results[RESULT_BYTES / 4] __attribute__((aligned(128)));
static int step_rc[STEPS];
static unsigned int failed_step;
static int failed_rc;
static unsigned int join_cause, join_status;

static int note(unsigned int step, int rc)
{
    step_rc[step - 1] = rc;
    if (rc != 0 && failed_step == 0) {
        failed_step = step;
        failed_rc = rc;
    }
    return rc;
}

static void report(void)
{
    unsigned int i;

    results[0] = failed_step;
    results[1] = (unsigned int)failed_rc;
    results[2] = join_cause;
    results[3] = join_status;
    for (i = 0; i < STEPS; i++)
        results[4 + i] = (unsigned int)step_rc[i];
    results[11] = 0;
    cgov_write_frame(results, RESULT_BYTES);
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

    /* Poison the buffer, so a record the SPU program never wrote is
     * visible as 0xEE. */
    memset(results, 0xEE, sizeof(results));

    ret = note(1, CGOV_SPU_IMAGE_OPEN(&image, SPU_ELF_PATH));
    if (ret != 0) {
        report();
        return 1;
    }

    memset(&grpattr, 0, sizeof(grpattr));
    grpattr.nsize = 9;
    grpattr.name = "test_grp";
    ret = note(2, sysSpuThreadGroupCreate(&group, 1, 100, &grpattr));
    if (ret != 0) {
        note(7, sysSpuImageClose(&image));
        report();
        return 2;
    }

    memset(&thrattr, 0, sizeof(thrattr));
    thrattr.nsize = 9;
    thrattr.name = "test_spu";
    memset(&thrargs, 0, sizeof(thrargs));
    thrargs.arg1 = (u64)(unsigned long)results;
    ret = note(3, sysSpuThreadInitialize(&thread, group, 0, &image,
                                         &thrattr, &thrargs));
    if (ret == 0) {
        ret = note(4, sysSpuThreadGroupStart(group));
        if (ret == 0)
            note(5, sysSpuThreadGroupJoin(group, &join_cause, &join_status));
    }

    note(6, sysSpuThreadGroupDestroy(group));
    note(7, sysSpuImageClose(&image));
    report();
    return failed_step == 0 ? 0 : (int)failed_step;
}
