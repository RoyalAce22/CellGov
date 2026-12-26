/* PPU program: the r3 of libgcm's cellGcmSetFlipMode for HSYNC with
 * noise, which sends lv1's flip mode 1.
 *
 * libgcm sends the flip mode to the kernel as operation 0x101 of
 * sys_rsx_context_attribute (674), and leaves the kernel's r3 in r3,
 * although the prototype has no result. The kernel returns 0x80010002
 * when lv1 refuses the operation.
 *
 * libgcm has two HSYNC modes, and both send lv1's flip mode 1. The other
 * one also sends sys_rsx_attribute (677) with a value that no clean run
 * sent, so this program leaves it out.
 *
 * The program puts VSYNC back. It flips no buffer and draws nothing. It
 * writes the result frame after each step, so a stop names its step.
 *
 * Payload, big-endian u64:
 *   0  the number of steps that ended
 *   1  r3 of rsxInit
 *   2  r3 of gcmSetFlipMode for VSYNC
 *   3  r3 of gcmSetFlipMode for HSYNC with noise
 *   4  r3 of gcmSetFlipMode for VSYNC again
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
#define STEPS 4
#define PAYLOAD ((1 + STEPS) * 8)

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

    ended(2, (u64)(s64)set_flip_mode(GCM_FLIP_VSYNC));
    ended(3, (u64)(s64)set_flip_mode(GCM_FLIP_HSYNC_AND_BREAK_EVERYTHING));
    ended(4, (u64)(s64)set_flip_mode(GCM_FLIP_VSYNC));
    return 0;
}
