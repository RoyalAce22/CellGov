/* PPU program: read SPU_Status of a raw SPU that runs, or stops with no
 * stop instruction, after an earlier stop that set each stop code bit.
 *
 * 1. Create one raw SPU and set its class 0 and class 2 interrupt masks
 *    to 0, so an SPU error is only latched in the interrupt status.
 * 2. Load the SPU image into its local store.
 * 3. For case k = 0..3: run the entry at 0, which stops with 0x3FFF, and
 *    read SPU_Status. Then start the entry at 0x40 * (k + 1).
 *      case 0  a branch to itself     case 1  a read of the empty inbound mailbox
 *      case 2  a met halt             case 3  an invalid instruction
 *    For cases 0 and 1, poll until the awaited status bit is set, read
 *    SPU_Status SAMPLES times, and request a stop. For each case, poll
 *    until the SPU stops, and read SPU_Status. Write the class 0 and
 *    class 2 interrupt status back to clear it.
 * 4. Destroy the raw SPU and write one CGOV frame.
 *
 * Payload layout (144 bytes, big-endian words):
 *   +0  step that failed (0 = none)
 *   +4  that step's return code
 *   +8  the two mask write rcs
 *   +16 four records of 8 words (32 bytes), one per case:
 *         +0  SPU_Status after the stop with 0x3FFF
 *         +4  the OR of the samples while the SPU runs (cases 0 and 1)
 *         +8  the AND of the same samples
 *         +12 the number of samples
 *         +16 SPU_Status after the second stop
 *         +20 the low word of the class 0 status after the second stop
 *         +24 two zero words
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
#define SPU_STATUS_WAITING 0x8u
#define SPU_STOP 0x0u
#define SPU_RUN 0x1u
#define CASE_STRIDE 0x40u
#define CASES 4
#define SAMPLES 1000u
#define MAX_POLLS 1000000u

struct Record {
    unsigned int coded_stop;
    unsigned int running_or;
    unsigned int running_and;
    unsigned int samples;
    unsigned int second_stop;
    unsigned int stat0;
    unsigned int zero[2];
};

struct Result {
    unsigned int failed_step;
    unsigned int failed_rc;
    unsigned int mask_set_rc[2];
    struct Record entry[CASES];
};

static const char SPU_ELF_PATH[] = "/app_home/spu_main.elf";

/* The status bit that shows that case k runs, or 0 for a case that stops
 * by itself. */
static const unsigned int AWAITED[CASES] = {SPU_STATUS_RUNNING, SPU_STATUS_WAITING, 0, 0};

static struct Result result __attribute__((aligned(128)));

static int __attribute__((noinline)) fail(unsigned int step, int rc)
{
    result.failed_step = step;
    result.failed_rc = (unsigned int)rc;
    cgov_write_frame(&result, sizeof(result));
    return (int)step;
}

static void start(sys_raw_spu_t spu, unsigned int entry)
{
    sysSpuRawWriteProblemStorage(spu, SPU_NextPC, entry);
    sysSpuRawWriteProblemStorage(spu, SPU_RunCtrl, SPU_RUN);
}

/* Poll until the SPU reports why it stopped; return SPU_Status. A read
 * right after the run write can come before the run bit shows, so a
 * status of 0 does not end the poll. */
static unsigned int wait_cause(sys_raw_spu_t spu)
{
    unsigned int status;
    unsigned int polls = 0;

    do {
        status = sysSpuRawReadProblemStorage(spu, SPU_Status);
        polls++;
    } while (((status & SPU_STATUS_RUNNING) != 0 || status == 0) && polls < MAX_POLLS);
    if ((status & SPU_STATUS_RUNNING) != 0)
        sysSpuRawWriteProblemStorage(spu, SPU_RunCtrl, SPU_STOP);
    return sysSpuRawReadProblemStorage(spu, SPU_Status);
}

/* Sample SPU_Status while the SPU runs, then stop the SPU; return the
 * status after the stop. */
static unsigned int sample(sys_raw_spu_t spu, unsigned int awaited, struct Record *rec)
{
    unsigned int status;
    unsigned int polls = 0;
    unsigned int i;

    do {
        status = sysSpuRawReadProblemStorage(spu, SPU_Status);
        polls++;
    } while ((status & awaited) == 0 && polls < MAX_POLLS);

    rec->running_and = 0xFFFFFFFFu;
    for (i = 0; i < SAMPLES; i++) {
        status = sysSpuRawReadProblemStorage(spu, SPU_Status);
        rec->running_or |= status;
        rec->running_and &= status;
    }
    rec->samples = SAMPLES;

    sysSpuRawWriteProblemStorage(spu, SPU_RunCtrl, SPU_STOP);
    polls = 0;
    do {
        status = sysSpuRawReadProblemStorage(spu, SPU_Status);
        polls++;
    } while ((status & SPU_STATUS_RUNNING) != 0 && polls < MAX_POLLS);
    return sysSpuRawReadProblemStorage(spu, SPU_Status);
}

int main(void)
{
    int ret;
    sys_raw_spu_t spu;
    sysSpuImage image;
    unsigned int k, i;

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

    for (k = 0; k < CASES; k++) {
        struct Record *rec = &result.entry[k];
        u64 stat = 0;

        start(spu, 0);
        rec->coded_stop = wait_cause(spu);

        start(spu, (k + 1) * CASE_STRIDE);
        if (AWAITED[k] != 0)
            rec->second_stop = sample(spu, AWAITED[k], rec);
        else
            rec->second_stop = wait_cause(spu);

        sysSpuRawGetIntStat(spu, 0, &stat);
        sysSpuRawSetIntStat(spu, 0, stat);
        rec->stat0 = (unsigned int)stat;
        sysSpuRawGetIntStat(spu, 2, &stat);
        sysSpuRawSetIntStat(spu, 2, stat);
    }

    sysSpuRawDestroy(spu);
    cgov_write_frame(&result, sizeof(result));
    return 0;
}
