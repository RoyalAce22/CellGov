/* PPU program: which mappings sys_rsx_context_iomap (672) makes in a
 * game's own RSX context with an I/O window of 512 MB.
 *
 * The program allocates GPU memory (668) and a context (670) with raw
 * calls. libgcm's gcmInitSystemMode refuses the system mode bit 0x400, so
 * the program cannot ask for the window through libgcm. The kernel keeps
 * the bits 0xFF0 of the mode and sends them to lv1's
 * gpu_context_allocate, which makes a window of 512 MB for the bit 0x400.
 * The bit 0x200 is the one that libgcm sets for a game.
 *
 * The kernel checks neither the I/O offset nor the flags of a map, and it
 * sends both to lv1's gpu_context_iomap. When lv1 refuses, the kernel
 * returns 0x80010002.
 *
 * Each call maps the same 1 MB of memory, in one page of 1 MB, with the
 * flags 0. The program starts no GPU command. It unmaps each page that it
 * can have mapped. The kernel frees the context and the GPU memory when
 * the process ends.
 *
 * Payload, big-endian u64:
 *   0        r3 of the GPU memory allocation
 *   1        r3 of the context allocation (SKIP: not sent)
 *   2        the system mode that the program sent
 *   3        the context id
 *   4..15    6 records of 2 words, one for each map: offset, r3
 *   16..23   4 records of 2 words, one for each unmap: offset, r3
 */

#include <sys/memory.h>
#include <sys/process.h>
#include <sys/tty.h>

#include "cgov_lv2.h"
#include "cgov_ppu.h"
#include "cgov_out.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define SYS_RSX_CONTEXT_ALLOCATE 670
#define SYS_RSX_CONTEXT_IOUNMAP  673

#define SKIP 0xDEADD00DULL
#define MB   0x100000ULL

#define SYSTEM_MODE 0x600ULL

#define HEADER  4
#define MAPS    6
#define UNMAPS  4
#define WORDS   (HEADER + MAPS * 2 + UNMAPS * 2)
#define PAYLOAD (WORDS * 8)

static const u64 maps[MAPS] = {
    0x00100000,
    0x0FF00000, /* the last page of the first 256 MB */
    0x10000000, /* the first page of the second 256 MB */
    0x1FF00000, /* the last page of 512 MB */
    0x20000000, /* the page past 512 MB */
    0x10210000, /* an offset inside a page */
};

static const u64 unmaps[UNMAPS] = {
    0x00100000, 0x0FF00000, 0x10000000, 0x1FF00000,
};

static volatile unsigned char out[PAYLOAD] __attribute__((aligned(128)));
static volatile u32 handle __attribute__((aligned(8)));
static volatile u32 id __attribute__((aligned(8)));
static volatile u64 address, dma_control, driver_info, reports;

#define EA(p) ((u64)(unsigned long)(const void *)(p))

CGOV_DEFINE_PUT(out)

int main(void)
{
    sys_mem_addr_t memory = 0;
    unsigned i;
    u64 rc;

    for (i = 0; i < WORDS; i++)
        put(i, SKIP);

    if (sysMemoryAllocate(MB, SYS_MEMORY_PAGE_SIZE_1M, &memory) != 0) {
        put(0, 0xA110CFA1ULL);
        cgov_write_frame(out, PAYLOAD);
        return 1;
    }
    rc = (u64)cgov_sc(SYS_RSX_MEMORY_ALLOCATE, EA(&handle), EA(&address), MB,
                      0x80000, 0x300000, 15, 8, 0);
    put(0, rc);
    if (rc != 0) {
        cgov_write_frame(out, PAYLOAD);
        return 1;
    }
    rc = (u64)cgov_sc(SYS_RSX_CONTEXT_ALLOCATE, EA(&id), EA(&dma_control),
                      EA(&driver_info), EA(&reports), handle, SYSTEM_MODE, 0,
                      0);
    put(1, rc);
    put(2, SYSTEM_MODE);
    if (rc != 0) {
        cgov_write_frame(out, PAYLOAD);
        return 1;
    }
    put(3, id);

    for (i = 0; i < MAPS; i++) {
        put(HEADER + i * 2, maps[i]);
        put(HEADER + i * 2 + 1,
            (u64)cgov_sc(SYS_RSX_CONTEXT_IOMAP, id, maps[i], memory, MB, 0, 0,
                         0, 0));
    }
    for (i = 0; i < UNMAPS; i++) {
        unsigned at = HEADER + (MAPS + i) * 2;

        put(at, unmaps[i]);
        put(at + 1, (u64)cgov_sc(SYS_RSX_CONTEXT_IOUNMAP, id, unmaps[i], MB, 0,
                                 0, 0, 0, 0));
    }

    cgov_write_frame(out, PAYLOAD);
    return 0;
}
