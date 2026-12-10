/* PPU program: what _sys_process_get_paramsfo (30) writes for a title
 * whose PARAM.SFO sets the numeric and string fields other than
 * TITLE_ID to values that are not zero.
 *
 * The program makes one call into a 256-byte buffer preset to the byte
 * sentinel 0xA5, and records the answer and every byte of the buffer,
 * so what the call wrote and how far it wrote are both visible. It
 * makes no object, no thread and no other call.
 *
 * lv2_paramsfo_long_title_id and lv2_paramsfo_no_title_id carry the same
 * main.c; the three differ in the PARAM.SFO their build.sh writes.
 *
 * Payload, big-endian u64 slots, 288 bytes:
 *     0  the first step that failed, 0 = none (1 = the call)
 *     8  that step's return code
 *    16  the return code of the call
 *    24  bytes of the buffer (256)
 *    32  the 256 bytes of the buffer after the call, as 32 slots
 */

#include <string.h>

#include <sys/process.h>

#include "cgov_out.h"
#include "cgov_lv2.h"
#include "cgov_ppu.h"

SYS_PROCESS_PARAM(1001, 0x10000)

/* _sys_process_get_paramsfo, the PARAM.SFO query; it takes one argument,
 * the output buffer, and no size. cgov_lv2_syscalls.h has no name for
 * this number [PS3DEVWIKI-LV2-SYSCALLS]. */
#define SC_GET_PARAMSFO 30

#define OUT_SENTINEL_BYTE 0xA5

#define OFF_FAIL_STEP 0
#define OFF_FAIL_RC   8
#define OFF_RC        16
#define OFF_BYTES     24
#define OFF_BUF       32
#define BUF_BYTES     256
#define PAYLOAD       (OFF_BUF + BUF_BYTES)

static volatile unsigned char result_buf[PAYLOAD] __attribute__((aligned(128)));

CGOV_DEFINE_PUT(result_buf)

static volatile unsigned char psfo_buf[BUF_BYTES] __attribute__((aligned(16)));

int main(void)
{
    unsigned int i;
    u64 rc;

    memset((void *)psfo_buf, OUT_SENTINEL_BYTE, sizeof(psfo_buf));
    rc = sc(SC_GET_PARAMSFO, (u64)(unsigned long)psfo_buf, 0, 0, 0);

    put(OFF_RC / 8u, rc);
    put(OFF_BYTES / 8u, BUF_BYTES);
    for (i = 0; i < BUF_BYTES; i++)
        result_buf[OFF_BUF + i] = psfo_buf[i];
    if (rc != 0) {
        put(OFF_FAIL_STEP / 8u, 1);
        put(OFF_FAIL_RC / 8u, rc);
    }

    cgov_write_frame(result_buf, PAYLOAD);
    return 0;
}
