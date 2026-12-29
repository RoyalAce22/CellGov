/* PPU program: read the MFC proxy status registers of one new raw SPU.
 *
 * 1. Create one raw SPU. Start nothing on it and queue no MFC command.
 * 2. Read MFC_QStatus, Prxy_QueryType, Prxy_QueryMask and
 *    Prxy_TagStatus.
 * 3. Write 0 to Prxy_QueryType, which cancels a query, and read it.
 * 4. Destroy the raw SPU and write one CGOV frame.
 *
 * Payload layout (32 bytes, big-endian words):
 *   +0  step that failed (0 = none)
 *   +4  that step's return code
 *   +8  MFC_QStatus         +12 Prxy_QueryType
 *   +16 Prxy_QueryMask      +20 Prxy_TagStatus
 *   +24 Prxy_QueryType after the write of 0
 *   +28 zero
 */

#include <string.h>

#include <sys/process.h>
#include <sys/spu.h>
#include <lv2/spu.h>
#include <sys/tty.h>

#include "cgov_out.h"

SYS_PROCESS_PARAM(1001, 0x10000)

struct Result {
    unsigned int failed_step;
    unsigned int failed_rc;
    unsigned int queue_status;
    unsigned int query_type;
    unsigned int query_mask;
    unsigned int tag_status;
    unsigned int query_type_after_0;
    unsigned int pad;
};

static struct Result result __attribute__((aligned(128)));

static int __attribute__((noinline)) finish(unsigned int step, int rc)
{
    result.failed_step = step;
    result.failed_rc = (unsigned int)rc;
    cgov_write_frame(&result, sizeof(result));
    return (int)step;
}

int main(void)
{
    int ret;
    sys_raw_spu_t spu;

    memset(&result, 0, sizeof(result));

    /* Initialization fails once the process has done it; the create
     * below is the step that must succeed. */
    sysSpuInitialize(6, 1);

    ret = sysSpuRawCreate(&spu, NULL);
    if (ret != 0)
        return finish(1, ret);

    result.queue_status = sysSpuRawReadProblemStorage(spu, MFC_QStatus);
    result.query_type = sysSpuRawReadProblemStorage(spu, Prxy_QueryType);
    result.query_mask = sysSpuRawReadProblemStorage(spu, Prxy_QueryMask);
    result.tag_status = sysSpuRawReadProblemStorage(spu, Prxy_TagStatus);

    sysSpuRawWriteProblemStorage(spu, Prxy_QueryType, 0);
    __asm__ volatile("eieio");
    result.query_type_after_0 = sysSpuRawReadProblemStorage(spu, Prxy_QueryType);

    ret = sysSpuRawDestroy(spu);
    if (ret != 0)
        return finish(2, ret);
    return finish(0, 0);
}
