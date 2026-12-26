/* PPU program: the return codes of libgcm's hardware cursor calls.
 *
 * libgcm keeps the image, the position and the state of the cursor in
 * its own memory. Only two of its calls reach the kernel:
 *
 *   gcmInitCursor    sys_rsx_context_attribute (674) with 0x10D, for
 *                    which the kernel sends lv1's 0x10B, part 1
 *   gcmUpdateCursor  0x10B with part 2 for a new image and part 3 for
 *                    the position, and 0x10C to hide and to show
 *
 * gcmUpdateCursor returns 0x80210003 when the kernel refuses one of
 * them. Each value is inside lv1's limits: the image is 0x4000 bytes at
 * an offset of a multiple of 0x800, and it is set before the cursor is
 * shown. The image is all zero.
 *
 * The program hides the cursor at the end. It flips no buffer and draws
 * nothing. It writes the result frame after each step, so a stop names
 * its step.
 *
 * Payload, big-endian u64:
 *   0  the number of steps that ended
 *   1  r3 of rsxInit
 *   2  r3 of gcmInitCursor
 *   3  the image's offset in local memory
 *   4  r3 of gcmSetCursorImageOffset
 *   5  r3 of gcmSetCursorPosition
 *   6  r3 of gcmUpdateCursor (image and position)
 *   7  r3 of gcmSetCursorEnable
 *   8  r3 of gcmUpdateCursor (hide, position, show)
 *   9  r3 of gcmSetCursorDisable
 *  10  r3 of gcmUpdateCursor (hide, position)
 */

#include <string.h>

#include <sys/memory.h>
#include <sys/process.h>
#include <sys/tty.h>
#include <rsx/gcm_sys.h>
#include <rsx/rsx.h>

#include "cgov_ppu.h"
#include "cgov_out.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define SKIP 0xDEADD00DULL
#define HOST_SIZE (1024 * 1024)
#define CMD_SIZE 0x10000
#define STEPS 10
#define PAYLOAD ((1 + STEPS) * 8)

#define IMAGE_ALIGNMENT 0x800
#define IMAGE_BYTES 0x4000
#define CURSOR_X 100
#define CURSOR_Y 100

static volatile unsigned char out[PAYLOAD] __attribute__((aligned(128)));
static gcmContextData *context;

CGOV_DEFINE_PUT(out)

static void ended(unsigned step, u64 value)
{
    put(step, value);
    put(0, step);
    cgov_write_frame(out, PAYLOAD);
}

int main(void)
{
    sys_mem_addr_t host = 0;
    volatile u32 *image;
    u32 offset = 0;
    unsigned i;
    s32 rc;

    for (i = 1; i <= STEPS; i++)
        put(i, SKIP);
    if (sysMemoryAllocate(HOST_SIZE, SYS_MEMORY_PAGE_SIZE_1M, &host) != 0)
        return 1;
    put(0, 0);
    cgov_write_frame(out, PAYLOAD);

    rc = rsxInit(&context, CMD_SIZE, HOST_SIZE, (void *)(unsigned long)host);
    ended(1, (u64)(s64)rc);
    if (rc != 0)
        return 1;

    rc = gcmInitCursor();
    ended(2, (u64)(s64)rc);
    if (rc != 0)
        return 1;

    image = (volatile u32 *)rsxMemalign(IMAGE_ALIGNMENT, IMAGE_BYTES);
    if (image == 0 || gcmAddressToOffset((void *)image, &offset) != 0
        || offset % IMAGE_ALIGNMENT != 0)
        return 1;
    for (i = 0; i < IMAGE_BYTES / 4; i++)
        image[i] = 0;
    ended(3, offset);

    ended(4, (u64)(s64)gcmSetCursorImageOffset(offset));
    ended(5, (u64)(s64)gcmSetCursorPosition(CURSOR_X, CURSOR_Y));
    rc = gcmUpdateCursor();
    ended(6, (u64)(s64)rc);
    if (rc != 0)
        return 1;
    ended(7, (u64)(s64)gcmSetCursorEnable());
    ended(8, (u64)(s64)gcmUpdateCursor());
    ended(9, (u64)(s64)gcmSetCursorDisable());
    ended(10, (u64)(s64)gcmUpdateCursor());
    return 0;
}
