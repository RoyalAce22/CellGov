/* PPU program: the r3 of libgcm's cellGcmSetFlipMode for VSYNC.
 *
 * libgcm sends the flip mode to the kernel as operation 0x101 of
 * sys_rsx_context_attribute (674), and leaves the kernel's r3 in r3,
 * although the prototype has no result. The kernel returns 0x80010002
 * when lv1 refuses the operation.
 *
 * Each call after the memory allocation is one that a clean run sent
 * before. The program flips no buffer and draws nothing. It writes the
 * result frame after each step, so a stop names its step.
 *
 * Payload, big-endian u64:
 *   0  the number of steps that ended
 *   1  r3 of rsxInit
 *   2  r3 of gcmSetDisplayBuffer for a 1920x1080 buffer
 *   3  r3 of gcmSetFlipMode for VSYNC
 *   4  the flip status after gcmResetFlipStatus
 *   5  the flip status after gcmSetFlipStatus
 */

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
#define STEPS 5
#define PAYLOAD ((1 + STEPS) * 8)

#define DISPLAY_WIDTH 1920u
#define DISPLAY_HEIGHT 1080u
#define DISPLAY_PITCH (DISPLAY_WIDTH * 4)

typedef s32 (*set_flip_mode_fn)(const u32);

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
    set_flip_mode_fn set_flip_mode = (set_flip_mode_fn)gcmSetFlipMode;
    sys_mem_addr_t host = 0;
    void *buffer;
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

    buffer = rsxMemalign(64, DISPLAY_PITCH * DISPLAY_HEIGHT);
    if (buffer == 0 || gcmAddressToOffset(buffer, &offset) != 0)
        return 1;
    ended(2, (u64)(s64)gcmSetDisplayBuffer(0, offset, DISPLAY_PITCH,
                                           DISPLAY_WIDTH, DISPLAY_HEIGHT));
    ended(3, (u64)(s64)set_flip_mode(GCM_FLIP_VSYNC));
    gcmResetFlipStatus();
    ended(4, gcmGetFlipStatus());
    gcmSetFlipStatus();
    ended(5, gcmGetFlipStatus());
    return 0;
}
