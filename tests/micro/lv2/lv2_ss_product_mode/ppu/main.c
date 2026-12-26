/* PPU probe: sys_ss_get_cache_of_product_mode (873) from a game process.
 *
 * The 4.93 kernel answers the call from the repository node
 * ss.param.product.mode of lpar 1, which it reads again at each call
 * [OFW-4.93 lv2_kernel a:0x8000000000226464-0x80000000002264A0]. It
 * copies the low byte of the node's first value to the caller
 * [OFW-4.93 lv2_kernel a:0x80000000002264A4-0x80000000002264C8].
 *
 * When the read fails, the kernel copies 0xFF instead
 * [OFW-4.93 lv2_kernel a:0x80000000002263F8-0x8000000000226404]. An
 * answer of 0xFF alone does not show that the node exists.
 *
 * Payload: big-endian u64 words, one per slot below, in this order.
 *   0  sc 873(buf) rc
 *   1  buf bytes 0-7 (pre-filled 0xEE)
 */

#include <sys/process.h>
#include <sys/tty.h>

#include "cgov_lv2.h"
#include "cgov_ppu.h"
#include "cgov_out.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define WORDS   2
#define PAYLOAD (WORDS * 8)

static volatile unsigned char out[PAYLOAD] __attribute__((aligned(128)));
static volatile unsigned char mode[8] __attribute__((aligned(16)));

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
    for (i = 0; i < sizeof(mode); i++)
        mode[i] = 0xEE;

    put(0, (u64)cgov_sc(SYS_SS_GET_CACHE_OF_PRODUCT_MODE, EA(mode),
                        0, 0, 0, 0, 0, 0, 0));
    put(1, be8(mode));

    cgov_write_frame(out, PAYLOAD);
    return 0;
}
