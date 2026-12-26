/* PPU probe: the read EEPROM packet of sys_ss_update_manager (863) for
 * the bytes that lv1 copies to ss.param nodes, from a root process.
 *
 * lv1's update manager makes one node of lpar 1 from each byte when it
 * starts, with the zero-extended byte as the first value:
 *   0x48C42  ss.param.hddcopy.mode [OFW-4.93 lv1 a:0x4F4A48-0x4F4AB4]
 *            [OFW-4.93 lv1 a:0x532068]
 *
 * The packet 0x600B takes the offset and a pointer to one byte
 * [OFW-4.93 lv2_kernel a:0x8000000000220E34-0x8000000000220E40]
 * [OFW-4.93 lv2_kernel a:0x8000000000224D8C-0x8000000000224DD0]. lv1
 * reads the offsets of its own list only
 * [OFW-4.93 lv1 a:0x4F2C30-0x4F2D5C]. The packet writes nothing to the
 * EEPROM.
 *
 * Payload: big-endian u64 words, two for each offset of `offsets`, in
 * its order.
 *   +0  sc 863(0x600B, offset, buf) rc
 *   +1  buf bytes 0-7 (pre-filled 0xEE)
 */

#include <sys/process.h>
#include <sys/tty.h>

#include "cgov_lv2.h"
#include "cgov_ppu.h"
#include "cgov_out.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define PACKET_READ_EEPROM 0x600B

static const u64 offsets[] = { 0x48C42 };

#define CASES   (sizeof(offsets) / sizeof(offsets[0]))
#define PAYLOAD (CASES * 16)

static volatile unsigned char out[PAYLOAD] __attribute__((aligned(128)));
static volatile unsigned char byte[8] __attribute__((aligned(16)));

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
    unsigned i, k;

    for (i = 0; i < PAYLOAD; i++)
        out[i] = 0;

    for (k = 0; k < CASES; k++) {
        for (i = 0; i < sizeof(byte); i++)
            byte[i] = 0xEE;
        put(2 * k, (u64)cgov_sc(SYS_SS_UPDATE_MANAGER, PACKET_READ_EEPROM,
                                offsets[k], EA(byte), 0, 0, 0, 0, 0));
        put(2 * k + 1, be8(byte));
    }

    cgov_write_frame(out, PAYLOAD);
    return 0;
}
