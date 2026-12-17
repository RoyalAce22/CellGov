/* PPU probe: sys_ss_get_open_psid (872) from a game process.
 *
 * The open PSID is a value the console derives from its own identity.
 * The manifest declares its 16 bytes an identity range, so the console
 * runner zeroes them before any file is written. The capture keeps the
 * return codes and the layout, and never the value.
 *
 * Payload: big-endian u64 words, one per slot below, in this order.
 *   0  sc 872(buf) rc
 *   1  buf bytes 0-7 (pre-filled 0xEE; identity)
 *   2  buf bytes 8-15 (pre-filled 0xEE; identity)
 *   3  sc 872(NULL) rc
 */

#include <sys/process.h>
#include <sys/tty.h>

#include "cgov_lv2.h"
#include "cgov_ppu.h"
#include "cgov_out.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define WORDS   4
#define PAYLOAD (WORDS * 8)

static volatile unsigned char out[PAYLOAD] __attribute__((aligned(128)));
static volatile unsigned char psid[16] __attribute__((aligned(16)));

#define EA(p) ((u64)(unsigned long)(const void *)(p))

CGOV_DEFINE_PUT(out)

static u64 be8(const volatile unsigned char *p)
{
    u64 v = 0;
    unsigned i;
    for (i = 0; i < 8; i++)
        v = v << 8 | p[i];
    return v;
}

int main(void)
{
    unsigned i;

    for (i = 0; i < PAYLOAD; i++)
        out[i] = 0;
    for (i = 0; i < sizeof(psid); i++)
        psid[i] = 0xEE;

    put(0, (u64)cgov_sc(SYS_SS_GET_OPEN_PSID, EA(psid), 0, 0, 0, 0, 0, 0, 0));
    put(1, be8(psid));
    put(2, be8(psid + 8));
    put(3, (u64)cgov_sc(SYS_SS_GET_OPEN_PSID, 0, 0, 0, 0, 0, 0, 0, 0));

    cgov_write_frame(out, PAYLOAD);
    return 0;
}
