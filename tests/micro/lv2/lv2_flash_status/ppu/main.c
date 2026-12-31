/* PPU probe: the status that sys_fs_stat (808) gives for directories of
 * /dev_flash below its root, and for directories and files of /dev_flash3.
 *
 * Every call is one read-only raw `sc`. The probe opens, creates and
 * changes nothing on either device. It writes the frame after each case,
 * so the result file names the last case that returned.
 *
 * Cases, in payload order:
 *    0  /dev_flash/sys/external/liblv2.sprx  (the file that lv2_fs_constants read)
 *    1  /dev_flash
 *    2  /dev_flash/sys
 *    3  /dev_flash/sys/external
 *    4  /dev_flash/vsh
 *    5  /dev_flash/vsh/module
 *    6  /dev_flash/data
 *    7  /dev_flash3
 *    8  /dev_flash3/data-revoke
 *    9  /dev_flash3/data-revoke/crl
 *   10  /dev_flash3/data-revoke/crl/CRL1
 *   11  /dev_flash3/data-revoke/drl/DRL1
 *
 * Payload: 4 big-endian u64 words for each case, 384 bytes:
 *   +0   the whole r3 of the call
 *   +8   st_mode << 32 | st_uid
 *   +16  st_gid << 32 | the count of the record's bytes
 *   +24  st_size
 * A word that the case did not give holds 0xEEEEEEEEEEEEEEEE.
 */

#include <string.h>

#include <sys/process.h>
#include <sys/tty.h>

#include "cgov_lv2.h"
#include "cgov_out.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define CASES 12
#define WORDS (4 * CASES)
#define SENTINEL 0xEEEEEEEEEEEEEEEEULL

static const char *const PATHS[CASES] = {
    "/dev_flash/sys/external/liblv2.sprx",
    "/dev_flash",
    "/dev_flash/sys",
    "/dev_flash/sys/external",
    "/dev_flash/vsh",
    "/dev_flash/vsh/module",
    "/dev_flash/data",
    "/dev_flash3",
    "/dev_flash3/data-revoke",
    "/dev_flash3/data-revoke/crl",
    "/dev_flash3/data-revoke/crl/CRL1",
    "/dev_flash3/data-revoke/drl/DRL1",
};

static volatile u64 result[WORDS] __attribute__((aligned(128)));
static volatile unsigned char buf[0x80] __attribute__((aligned(16)));

#define EA(p) ((unsigned long)(const void *)(p))

static u64 be32(volatile unsigned char *p)
{
    return ((u64)p[0] << 24) | ((u64)p[1] << 16) | ((u64)p[2] << 8) | p[3];
}

static u64 be64(volatile unsigned char *p)
{
    return (be32(p) << 32) | be32(p + 4);
}

/* The index of the last byte of `buf` that the call changed, plus one. */
static u64 written(void)
{
    unsigned int i = sizeof(buf);
    while (i > 0 && buf[i - 1] == 0xEE)
        i--;
    return i;
}

int main(void)
{
    unsigned int i;

    for (i = 0; i < WORDS; i++)
        result[i] = SENTINEL;

    for (i = 0; i < CASES; i++) {
        volatile u64 *words = &result[4 * i];

        memset((void *)buf, 0xEE, sizeof(buf));
        words[0] = (u64)cgov_sc(SYS_FS_STAT, EA(PATHS[i]), EA(buf), 0, 0, 0, 0, 0, 0);
        if (words[0] == 0) {
            words[1] = (be32(buf) << 32) | be32(buf + 4);
            words[2] = (be32(buf + 8) << 32) | written();
            words[3] = be64(buf + 36);
        }
        cgov_write_frame(result, sizeof(result));
    }
    return 0;
}
