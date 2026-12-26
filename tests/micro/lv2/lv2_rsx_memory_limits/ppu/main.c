/* PPU program: how much of each GPU memory resource
 * sys_rsx_memory_allocate (668) gives a game.
 *
 * The kernel sends the third to seventh arguments to lv1's
 * gpu_memory_allocate: a size in the local memory and the amounts of
 * four other GPU resources. The program sends raw calls and brings up no
 * RSX context, so no other allocation of this process takes a share.
 *
 * Calls 0 to 5 each ask for too much of one resource, or for a size that
 * is not a multiple of 1 MB, while the process holds nothing. Call 6 asks
 * for all of the four other resources. Calls 7 to 10 each ask for one
 * more unit of one of them. Call 11 asks for less than one unit of two.
 *
 * The program sends no call with a size of 0. If lv1 accepted one, the
 * kernel would map no memory for the handle, and it stops the console
 * when it cannot unmap a handle's memory.
 *
 * The process frees nothing: the kernel frees each allocation when the
 * process ends. The kernel's table holds 8 handles of a process, so the
 * program stops at MAX_HELD allocations.
 *
 * Payload: 12 records of 8 big-endian u64, one for each call:
 *   0..4  the third to seventh arguments
 *   5     r3 (SKIP when not sent)
 *   6     the handle word (FILL when the call wrote none)
 *   7     the address (FILL when the call wrote none)
 */

#include <sys/process.h>
#include <sys/tty.h>

#include "cgov_lv2.h"
#include "cgov_ppu.h"
#include "cgov_out.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define SKIP     0xDEADD00DULL
#define FILL     0xCCCCCCCCULL
#define MB       0x100000ULL
#define MAX_HELD 6

#define CALLS   12
#define WORDS   8
#define PAYLOAD (CALLS * WORDS * 8)

static const u64 amounts[CALLS][5] = {
    { 255 * MB, 0, 0, 0, 0 },
    { MB + MB / 2, 0, 0, 0, 0 },
    { MB, 0x80400, 0, 0, 0 },
    { MB, 0, 0x301000, 0, 0 },
    { MB, 0, 0, 16, 0 },
    { MB, 0, 0, 0, 9 },
    { MB, 0x80000, 0x300000, 15, 8 },
    { MB, 0x400, 0, 0, 0 },
    { MB, 0, 0x1000, 0, 0 },
    { MB, 0, 0, 1, 0 },
    { MB, 0, 0, 0, 1 },
    { MB, 0x3FF, 0xFFF, 0, 0 },
};

static volatile unsigned char out[PAYLOAD] __attribute__((aligned(128)));
static volatile u32 handle_word __attribute__((aligned(8)));
static volatile u64 addr_word;

#define EA(p) ((u64)(unsigned long)(const void *)(p))

CGOV_DEFINE_PUT(out)

int main(void)
{
    unsigned call, i, held = 0;

    for (call = 0; call < CALLS; call++) {
        const u64 *a = amounts[call];
        unsigned at = call * WORDS;
        u64 rc = SKIP;

        handle_word = (u32)FILL;
        addr_word = FILL;
        if (held < MAX_HELD) {
            rc = (u64)cgov_sc(SYS_RSX_MEMORY_ALLOCATE, EA(&handle_word),
                              EA(&addr_word), a[0], a[1], a[2], a[3], a[4], 0);
            if (rc == 0)
                held++;
        }
        for (i = 0; i < 5; i++)
            put(at + i, a[i]);
        put(at + 5, rc);
        put(at + 6, handle_word);
        put(at + 7, addr_word);
    }

    cgov_write_frame(out, PAYLOAD);
    return 0;
}
