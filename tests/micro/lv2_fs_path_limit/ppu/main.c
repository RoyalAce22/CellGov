/* PPU probe: where sys_fs_stat (808) stops taking a long path. Every
 * path names nothing, so a path the kernel takes answers ENOENT; it
 * starts /dev_hdd0/tmp/cgov_fspl_missing and goes on in components of
 * 'a' no longer than 200 bytes. The probe creates nothing.
 *
 * Payload: big-endian u64 words, one per length in LENS: 808's return
 * code for a path of that many bytes before the NUL.
 */

#include <string.h>

#include <sys/process.h>
#include <sys/tty.h>

#include "cgov_lv2.h"
#include "cgov_out.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define SYS_FS_STAT 808

static const unsigned int LENS[16] = {
    1024, 1025, 1026, 1027, 1028, 1032, 1040, 1056,
    1088, 1152, 1280, 1536, 2047, 2048, 4095, 4096,
};
#define NLENS 16

static const char BASE[] = "/dev_hdd0/tmp/cgov_fspl_missing";

static volatile u64 result[NLENS] __attribute__((aligned(128)));
static volatile unsigned char stat_buf[64] __attribute__((aligned(16)));
static char path[4200] __attribute__((aligned(16)));

#define EA(p) ((unsigned long)(const void *)(p))

/* `path` = BASE, then components of 'a' (none longer than 200 bytes)
 * making `len` bytes before the NUL. */
static void long_path(unsigned len)
{
    unsigned at = strlen(BASE);
    memcpy(path, BASE, at);
    while (at < len) {
        unsigned run = 0;
        path[at++] = '/';
        while (at < len && run < 200) {
            path[at++] = 'a';
            run++;
        }
    }
    if (path[len - 1] == '/')
        path[len - 1] = 'a';
    path[len] = 0;
}

int main(void)
{
    unsigned i;
    for (i = 0; i < NLENS; i++) {
        long_path(LENS[i]);
        result[i] = (u64)cgov_sc(SYS_FS_STAT, EA(path), EA(stat_buf), 0, 0, 0, 0, 0, 0);
    }
    cgov_write_frame(result, sizeof(result));
    return 0;
}
