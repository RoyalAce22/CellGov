/* PPU program: which mappings sys_rsx_context_iomap (672) makes in a
 * game's own RSX context.
 *
 * The kernel checks the context, the memory and the size of the call. It
 * checks neither the I/O offset nor the flags, and it sends both to lv1's
 * gpu_context_iomap. When lv1 refuses, the kernel returns 0x80010002.
 *
 * The program brings up an RSX context with rsxInit (libgcm's
 * cellGcmInit). libgcm does not give the context's id. An id is
 * 0x55555555 XOR the context's slot, and the XMB holds slot 0, so the
 * program maps one page with the ids of slots 1 to 3 and keeps the first
 * id that the kernel takes.
 *
 * Each call maps the same 1 MB of memory, in one page of 1 MB, at an
 * offset away from libgcm's own mapping at offset 0. The RSX reads
 * nothing through these mappings. The program unmaps each page that it
 * can have mapped before it ends.
 *
 * Payload, big-endian u64:
 *   0        r3 of rsxInit
 *   1        the system mode in the driver-info block
 *   2        the id that the kernel took (SKIP when it took none)
 *   3..5     r3 of the map with the ids of slots 1 to 3 (SKIP: not sent)
 *   6..26    7 records of 3 words, one for each map: offset, flags, r3
 *   27..32   3 records of 2 words, one for each unmap: offset, r3
 */

#include <sys/memory.h>
#include <sys/process.h>
#include <sys/tty.h>
#include <rsx/gcm_sys.h>
#include <rsx/rsx.h>

#include "cgov_lv2.h"
#include "cgov_ppu.h"
#include "cgov_out.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define SYS_RSX_CONTEXT_IOUNMAP 673

#define SKIP 0xDEADD00DULL
#define MB   0x100000ULL

#define CMD_SIZE 0x10000

/* The driver-info block is 1 MB below label 0, and holds the system mode
 * at +0x50. */
#define DRIVER_INFO_BELOW_LABEL0 0x100000UL
#define SYSTEM_MODE_AT           0x50UL

#define ID_OF_SLOT(slot) (0x55555555ULL ^ (slot))
#define SLOTS            3

#define HEADER  6
#define MAPS    7
#define UNMAPS  3
#define WORDS   (HEADER + MAPS * 3 + UNMAPS * 2)
#define PAYLOAD (WORDS * 8)

static const u64 maps[MAPS][2] = {
    { 0x00100000, 0 },                     /* the default flags */
    { 0x0FF00000, 0 },                     /* the last page of 256 MB */
    { 0x10000000, 0 },                     /* the page past 256 MB */
    { 0x00210000, 0 },                     /* an offset inside a page */
    { 0x00300000, 1 },                     /* a flag that no IOPTE takes */
    { 0x00300000, 0x4000000000000000ULL }, /* read only */
    { 0x00300000, 0x2000000000000000ULL }, /* no page protection bit */
};

static const u64 unmaps[UNMAPS] = { 0x00100000, 0x0FF00000, 0x00300000 };

static volatile unsigned char out[PAYLOAD] __attribute__((aligned(128)));
static gcmContextData *context;

CGOV_DEFINE_PUT(out)

static u64 map(u64 id, u64 offset, u64 memory, u64 flags)
{
    return (u64)cgov_sc(SYS_RSX_CONTEXT_IOMAP, id, offset, memory, MB, flags,
                        0, 0, 0);
}

int main(void)
{
    sys_mem_addr_t host = 0, memory = 0;
    unsigned long label0;
    u64 id = SKIP, rc;
    unsigned i;

    for (i = 0; i < WORDS; i++)
        put(i, SKIP);

    if (sysMemoryAllocate(MB, SYS_MEMORY_PAGE_SIZE_1M, &host) != 0 ||
        sysMemoryAllocate(MB, SYS_MEMORY_PAGE_SIZE_1M, &memory) != 0) {
        put(0, 0xA110CFA1ULL);
        cgov_write_frame(out, PAYLOAD);
        return 1;
    }
    rc = (u64)(s64)rsxInit(&context, CMD_SIZE, MB, (void *)(unsigned long)host);
    put(0, rc);
    if (rc != 0) {
        cgov_write_frame(out, PAYLOAD);
        return 1;
    }
    label0 = (unsigned long)gcmGetLabelAddress(0);
    put(1, *(volatile u32 *)(label0 - DRIVER_INFO_BELOW_LABEL0 + SYSTEM_MODE_AT));

    for (i = 0; i < SLOTS; i++) {
        rc = map(ID_OF_SLOT(i + 1), maps[0][0], memory, maps[0][1]);
        put(3 + i, rc);
        if (rc == 0) {
            id = ID_OF_SLOT(i + 1);
            break;
        }
    }
    put(2, id);
    if (id == SKIP) {
        cgov_write_frame(out, PAYLOAD);
        return 1;
    }

    for (i = 0; i < MAPS; i++) {
        unsigned at = HEADER + i * 3;

        put(at, maps[i][0]);
        put(at + 1, maps[i][1]);
        put(at + 2, map(id, maps[i][0], memory, maps[i][1]));
    }
    for (i = 0; i < UNMAPS; i++) {
        unsigned at = HEADER + MAPS * 3 + i * 2;

        put(at, unmaps[i]);
        put(at + 1, (u64)cgov_sc(SYS_RSX_CONTEXT_IOUNMAP, id, unmaps[i], MB, 0,
                                 0, 0, 0, 0));
    }

    cgov_write_frame(out, PAYLOAD);
    return 0;
}
