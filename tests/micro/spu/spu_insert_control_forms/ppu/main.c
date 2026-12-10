/* PPU program: run the spu_insert_control_forms SPU program and report the
 * CGOV_PAYLOAD_BYTES-byte result as one CGOV frame.
 *
 * The steps, each of which records its own return code in the payload
 * header, and the first of which to fail is named there too:
 *
 *   1. sysSpuImageOpen        load the SPU image
 *   2. sysSpuThreadGroupCreate   a group of one thread
 *   3. sysSpuThreadInitialize    the thread, passing the result EA
 *   4. sysSpuThreadGroupStart
 *   5. sysSpuThreadGroupJoin
 *   6. sysSpuThreadGroupDestroy
 *   7. sysSpuImageClose
 *
 * Steps 6 and 7 destroy the only two kernel objects the test creates,
 * and they run on every path that got far enough to create them,
 * before the frame is written, so their return codes are in it.
 *
 * The buffer starts out filled with 0xEE, so a record the SPU program
 * never DMA'd back is visible as poison rather than as zeros.
 */

#include <string.h>

#include <sys/process.h>
#include <sys/spu.h>
#include <lv2/spu.h>
#include <sys/tty.h>

#include "cgov_out.h"
#include "cgov_spu_load.h"

/* The record and payload layout, shared with the SPU program and with
 * host_check.c: the only place a size is written. */
#include "../spu/pack.h"

SYS_PROCESS_PARAM(1001, 0x10000)

static unsigned char results[CGOV_PAYLOAD_BYTES] __attribute__((aligned(128)));

static unsigned int step_rc[8];
static unsigned int first_step;
static unsigned int first_rc;

static const char SPU_ELF_PATH[] = "/app_home/spu_main.elf";

static void put32(unsigned int word, unsigned int v)
{
    unsigned char *p = results + word * 4;

    p[0] = (unsigned char)(v >> 24);
    p[1] = (unsigned char)(v >> 16);
    p[2] = (unsigned char)(v >> 8);
    p[3] = (unsigned char)v;
}

static void note(unsigned int step, int rc)
{
    step_rc[step] = (unsigned int)rc;
    if (rc != 0 && first_step == 0) {
        first_step = step;
        first_rc = (unsigned int)rc;
    }
}

int main(void)
{
    int rc;
    sysSpuImage image;
    sys_spu_group_t group;
    sys_spu_thread_t thread;
    sysSpuThreadGroupAttribute grpattr;
    sysSpuThreadAttribute thrattr;
    sysSpuThreadArgument thrargs;
    unsigned int cause = 0, status = 0, i;

    memset(results, 0xEE, sizeof(results));

    rc = CGOV_SPU_IMAGE_OPEN(&image, SPU_ELF_PATH);
    note(1, rc);
    if (rc == 0) {
        memset(&grpattr, 0, sizeof(grpattr));
        grpattr.nsize = 9;
        grpattr.name = "test_grp";
        rc = sysSpuThreadGroupCreate(&group, 1, 100, &grpattr);
        note(2, rc);
        if (rc == 0) {
            memset(&thrattr, 0, sizeof(thrattr));
            thrattr.nsize = 9;
            thrattr.name = "test_spu";
            memset(&thrargs, 0, sizeof(thrargs));
            thrargs.arg1 = (u64)(unsigned long)results;
            rc = sysSpuThreadInitialize(&thread, group, 0, &image,
                                        &thrattr, &thrargs);
            note(3, rc);
            if (rc == 0) {
                rc = sysSpuThreadGroupStart(group);
                note(4, rc);
                if (rc == 0) {
                    rc = sysSpuThreadGroupJoin(group, &cause, &status);
                    note(5, rc);
                }
            }
            note(6, sysSpuThreadGroupDestroy(group));
        }
        note(7, sysSpuImageClose(&image));
    }

    for (i = 0; i < CGOV_HEADER_WORDS; i++)
        put32(i, 0);
    put32(CGOV_H_FAIL_STEP, first_step);
    put32(CGOV_H_FAIL_RC, first_rc);
    put32(CGOV_H_CASES, CGOV_CASES);
    put32(CGOV_H_REC_BYTES, CGOV_REC_BYTES);
    put32(CGOV_H_HDR_BYTES, CGOV_HEADER_BYTES);
    put32(CGOV_H_PAYLOAD, CGOV_PAYLOAD_BYTES);
    for (i = 1; i <= 7; i++)
        put32(CGOV_H_STEP_RC + i - 1, step_rc[i]);
    put32(CGOV_H_CAUSE, cause);
    put32(CGOV_H_STATUS, status);

    cgov_write_frame(results, CGOV_PAYLOAD_BYTES);
    return (int)first_step;
}
