/* PPU program: one read of the structural parameters word (HCSPARAMS) of
 * the EHCI host controller of bus 1 device 1, through the running 4.93
 * kernel's own mapping of the controller's registers.
 *
 * The EHCI capability registers start at the region's first byte:
 * CAPLENGTH (byte +0), HCIVERSION (halfword +2), HCSPARAMS (word +4)
 * [EHCI p:13 s:2.2]. The kernel maps the region of bus address 0x3810000
 * at 0x8000000100011000 and keeps the region's address plus CAPLENGTH,
 * 0x8000000100011010, in its controller object (lv2_device_register_copies).
 *
 * The CFW's lv2 peek (syscall 6) is a doubleword load. So the one MMIO
 * read is the doubleword at 0x8000000100011000: CAPLENGTH, a reserved
 * byte, HCIVERSION and HCSPARAMS. It is the smallest aligned span the
 * peek can read that holds HCSPARAMS. The probe makes it once.
 *
 * Before it, the probe reads the eleven kernel words that
 * lv2_device_register_copies captured: the TOC word, the TOC slot and
 * global pointer of the USB controller manager, the manager's kind 1
 * controller, that controller's device object, kind word and register
 * address, the device's mapping, and the mapping's bus address,
 * effective address and length. Each is read only when every word before
 * it holds its captured value, and the MMIO read is made only when all
 * eleven do. Every address is a constant: the probe never reads at an
 * address it read from the kernel. It reads no other controller
 * register, calls nothing in the kernel and writes no kernel memory.
 *
 * Result layout (16 * READS bytes, big-endian): per read, u64 the address,
 * then u64 the doubleword the peek returned. A read the probe skipped
 * holds address 0 and doubleword 0. The last read is the MMIO read.
 */

#include <string.h>

#include <ppu-types.h>
#include <sys/process.h>
#include <sys/tty.h>

#include "cgov_lv2.h"
#include "cgov_out.h"

SYS_PROCESS_PARAM(1001, 0x10000)

/* The CFW's lv2 peek: r3 = address in, the 64-bit word there out. */
#define CFW_LV2_PEEK 6

/* The region's effective address: the capability registers. */
#define EHCI_CAPS 0x8000000100011000ULL

struct locator {
    u64 addr;
    u64 value;
};

/* The words lv2_device_register_copies captured, in the order the
 * kernel's pointers lead from one to the next. */
static const struct locator LOCATORS[] = {
    { 0x8000000000003000ULL, 0x800000000034fbb0ULL }, /* TOC word */
    { 0x8000000000350730ULL, 0x8000000000474c00ULL }, /* TOC slot r2 + 2944 */
    { 0x8000000000474c00ULL, 0x80000000004b0600ULL }, /* global pointer: the manager */
    { 0x80000000004b0608ULL, 0x80000000004d4000ULL }, /* manager +8: controller of kind 1 */
    { 0x80000000004d4028ULL, 0x80000000004ac780ULL }, /* controller +40: device object */
    { 0x80000000004d4030ULL, 0x0200000000000001ULL }, /* controller +48: N_PORTS copy 2, kind 1 */
    { 0x80000000004d4080ULL, 0x8000000100011010ULL }, /* controller +128: region + CAPLENGTH */
    { 0x80000000004ac7d0ULL, 0x80000000004aca00ULL }, /* device +80: its mapping */
    { 0x80000000004aca30ULL, 0x0000000003810000ULL }, /* mapping +48: bus address */
    { 0x80000000004aca38ULL, EHCI_CAPS },             /* mapping +56: effective address */
    { 0x80000000004aca40ULL, 0x0000000000010000ULL }, /* mapping +64: length */
};

#define LOCATOR_COUNT (sizeof(LOCATORS) / sizeof(LOCATORS[0]))
#define READS (LOCATOR_COUNT + 1)

static volatile u64 result[2 * READS] __attribute__((aligned(128)));

static u64 peek(u64 addr)
{
    return (u64)cgov_sc(CFW_LV2_PEEK, addr, 0, 0, 0, 0, 0, 0, 0);
}

static u64 read_at(unsigned int index, u64 addr)
{
    u64 value = peek(addr);
    result[2 * index] = addr;
    result[2 * index + 1] = value;
    return value;
}

int main(void)
{
    unsigned int index;

    memset((void *)result, 0, sizeof(result));

    for (index = 0; index < LOCATOR_COUNT; index++) {
        if (read_at(index, LOCATORS[index].addr) != LOCATORS[index].value)
            break;
    }

    if (index == LOCATOR_COUNT)
        read_at(LOCATOR_COUNT, EHCI_CAPS);

    cgov_write_frame(result, sizeof(result));
    return 0;
}
