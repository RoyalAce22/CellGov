/* PPU program: read SPU_Status of a raw SPU after a met halt that follows
 * a stop which set each stop code bit.
 *
 * 1. Create one raw SPU and set its class 0 and class 2 interrupt masks
 *    to 0, so an SPU error is only latched in the interrupt status.
 * 2. Load the SPU image into its local store.
 * 3. Run the entry at 0, which stops with 0x3FFF, and read SPU_Status.
 * 4. Run the entry at 0x40, which halts, and read SPU_Status.
 * 5. Write the class 0 and class 2 interrupt status back to clear it,
 *    destroy the raw SPU and write one CGOV frame.
 *
 * Payload layout (32 bytes, big-endian words):
 *   +0  step that failed (0 = none)
 *   +4  that step's return code
 *   +8  the two mask write rcs
 *   +16 SPU_Status after the stop with 0x3FFF
 *   +20 SPU_Status after the halt
 *   +24 the low word of the class 0 status after the halt
 *   +28 zero
 */

#include <string.h>

#include <sys/process.h>
#include <sys/spu.h>
#include <lv2/spu.h>
#include <sys/tty.h>

#include "cgov_out.h"
#include "cgov_spu_load.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define SPU_STATUS_RUNNING 0x1u
#define SPU_STOP 0x0u
#define SPU_RUN 0x1u
#define HALT_AT 0x40u
#define MAX_POLLS 1000000u

struct Result {
    unsigned int failed_step;
    unsigned int failed_rc;
    unsigned int mask_set_rc[2];
    unsigned int coded_stop;
    unsigned int halted;
    unsigned int stat0;
    unsigned int zero;
};

static const char SPU_ELF_PATH[] = "/app_home/spu_main.elf";

static struct Result result __attribute__((aligned(128)));

static int __attribute__((noinline)) fail(unsigned int step, int rc)
{
    result.failed_step = step;
    result.failed_rc = (unsigned int)rc;
    cgov_write_frame(&result, sizeof(result));
    return (int)step;
}

/* Run the SPU from `entry` until it stops; return SPU_Status. */
static unsigned int run_from(sys_raw_spu_t spu, unsigned int entry)
{
    unsigned int status;
    unsigned int polls = 0;

    sysSpuRawWriteProblemStorage(spu, SPU_NextPC, entry);
    sysSpuRawWriteProblemStorage(spu, SPU_RunCtrl, SPU_RUN);
    /* A read right after the run write can come before the run bit
     * shows, so a status of 0 does not end the poll. */
    do {
        status = sysSpuRawReadProblemStorage(spu, SPU_Status);
        polls++;
    } while (((status & SPU_STATUS_RUNNING) != 0 || status == 0) && polls < MAX_POLLS);
    if ((status & SPU_STATUS_RUNNING) != 0)
        sysSpuRawWriteProblemStorage(spu, SPU_RunCtrl, SPU_STOP);
    return sysSpuRawReadProblemStorage(spu, SPU_Status);
}

int main(void)
{
    int ret;
    sys_raw_spu_t spu;
    sysSpuImage image;
    unsigned int i;
    u64 stat = 0;

    memset(&result, 0, sizeof(result));

    /* Initialization fails once the process has done it; the create
     * below is the step that must succeed. */
    sysSpuInitialize(6, 1);

    ret = sysSpuRawCreate(&spu, NULL);
    if (ret != 0)
        return fail(1, ret);

    for (i = 0; i < 2; i++)
        result.mask_set_rc[i] = (unsigned int)sysSpuRawSetIntMask(spu, i * 2, 0);

    ret = CGOV_SPU_IMAGE_OPEN(&image, SPU_ELF_PATH);
    if (ret != 0) {
        sysSpuRawDestroy(spu);
        return fail(2, ret);
    }

    ret = sysSpuRawImageLoad(spu, &image);
    if (ret != 0) {
        sysSpuRawDestroy(spu);
        return fail(3, ret);
    }

    result.coded_stop = run_from(spu, 0);
    result.halted = run_from(spu, HALT_AT);

    sysSpuRawGetIntStat(spu, 0, &stat);
    sysSpuRawSetIntStat(spu, 0, stat);
    result.stat0 = (unsigned int)stat;
    sysSpuRawGetIntStat(spu, 2, &stat);
    sysSpuRawSetIntStat(spu, 2, stat);

    sysSpuRawDestroy(spu);
    cgov_write_frame(&result, sizeof(result));
    return 0;
}
