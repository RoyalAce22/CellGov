/* PPU program: create, run once and destroy three raw SPUs, one after
 * another. Each run leaves its SPE for the next one as LEAVE[] says.
 *
 * Payload layout (160 bytes, big-endian):
 *   +0    three 32-byte rounds: the SPU's seven words at 0x2000 + 16 k
 *         (the SPU program's header comment names them), then the
 *         SPU_Status after the run
 *   +96   three rounds' time bases: a u64 before the run starts and a
 *         u64 after its stop
 *   +144  u32 the failed step (0 = none)
 *   +148  u32 that step's return code
 *   +152  u32 the round that failed
 *   +156  u32 0x44454353 when every round ran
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

#define ROUNDS 3u
#define SPU_WORDS 7u
#define WORDS_LS 0x2000u
#define LEAVE_LS 0x3000u
#define DONE 0x44454353u

#define SPU_STATUS_RUNNING 0x1u
#define SPU_STOP 0x0u
#define SPU_RUN 0x1u
#define MAX_POLLS 1000000u

/* What each round leaves: a running odd count, a pending Tm, and a count
 * that no round reads. */
static const unsigned int LEAVE[ROUNDS] = { 1, 0, 1 };

struct Round {
    unsigned int spu_word[SPU_WORDS];
    unsigned int status;
};

struct Result {
    struct Round round[ROUNDS];
    u64 time[ROUNDS][2];
    unsigned int failed_step;
    unsigned int failed_rc;
    unsigned int failed_round;
    unsigned int done;
};

static const char SPU_ELF_PATH[] = "/app_home/spu_main.elf";

static struct Result result __attribute__((aligned(128)));

static int __attribute__((noinline)) fail(unsigned int step, int rc,
                                          unsigned int round)
{
    result.failed_step = step;
    result.failed_rc = (unsigned int)rc;
    result.failed_round = round;
    cgov_write_frame(&result, sizeof(result));
    return (int)step;
}

/* Run the SPU from address 0 until it stops; return SPU_Status. */
static unsigned int run(sys_raw_spu_t spu)
{
    unsigned int status;
    unsigned int polls = 0;

    sysSpuRawWriteProblemStorage(spu, SPU_NextPC, 0);
    sysSpuRawWriteProblemStorage(spu, SPU_RunCtrl, SPU_RUN);
    /* A read right after the run write can come before the run bit
     * shows, so wait for a stop reason, not just for the run bit to
     * clear. */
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
    sys_raw_spu_t spu;
    sysSpuImage image;
    unsigned int r, i;
    u64 stat;
    int ret;

    memset(&result, 0, sizeof(result));

    /* Initialization fails once the process has done it; the create
     * below is the step that must succeed. */
    sysSpuInitialize(6, 1);

    ret = CGOV_SPU_IMAGE_OPEN(&image, SPU_ELF_PATH);
    if (ret != 0)
        return fail(1, ret, 0);

    for (r = 0; r < ROUNDS; r++) {
        ret = sysSpuRawCreate(&spu, NULL);
        if (ret != 0)
            return fail(2, ret, r);
        for (i = 0; i <= 2; i += 2) {
            ret = sysSpuRawSetIntMask(spu, i, 0);
            if (ret != 0) {
                sysSpuRawDestroy(spu);
                return fail(3, ret, r);
            }
        }
        ret = sysSpuRawImageLoad(spu, &image);
        if (ret != 0) {
            sysSpuRawDestroy(spu);
            return fail(4, ret, r);
        }
        sysSpuRawWriteLocalStorage(spu, LEAVE_LS, LEAVE[r]);

        result.time[r][0] = timebase();
        result.round[r].status = run(spu);
        result.time[r][1] = timebase();

        for (i = 0; i <= 2; i += 2) {
            sysSpuRawGetIntStat(spu, i, &stat);
            sysSpuRawSetIntStat(spu, i, stat);
        }
        for (i = 0; i < SPU_WORDS; i++)
            result.round[r].spu_word[i] =
                sysSpuRawReadLocalStorage(spu, WORDS_LS + i * 16);

        ret = sysSpuRawDestroy(spu);
        if (ret != 0)
            return fail(5, ret, r);
    }
    result.done = DONE;
    cgov_write_frame(&result, sizeof(result));
    return 0;
}
