/* PPU probe: a call into a buffer in the title's data segment that holds
 * `li r3,1; blr`.
 *
 * The buffer is an initialized static array, so the ELF places it in the
 * writable data segment. The probe runs
 * dcbst, sync, icbi and isync over its block and calls it with bctrl. A
 * progress record naming the step goes to the result file first, so a
 * run that ends at the call leaves that record.
 *
 * Payload (big-endian u32 words):
 *   0  DONE ("CALD") once the call returned, PROGRESS ("PROG") in a
 *      progress record
 *   1  the step a progress record names (0 otherwise)
 *   2  r3 the call returned
 *   3  the low 32 bits of the buffer's address
 *   4..7  0
 */

#include <string.h>

#include <sys/process.h>
#include <sys/tty.h>

#include "cgov_out.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define WORDS 8
#define DONE     0x43414C44u /* "CALD" */
#define PROGRESS 0x50524F47u /* "PROG" */

#define LI_R3_1 0x38600001u
#define BLR     0x4E800020u

static volatile unsigned int result[WORDS] __attribute__((aligned(128)));

/* The initializer places it in .data. */
static volatile unsigned int code[32] __attribute__((aligned(128))) = {
    LI_R3_1, BLR,
};

/* Runs dcbst, sync, icbi and isync over the block at `at` and calls it.
 * Returns the r3 the call leaves. */
static unsigned int sync_call(volatile unsigned int *at)
{
    unsigned long long r;
    __asm__ volatile(
        "dcbst 0,%1\n\t"
        "sync\n\t"
        "icbi 0,%1\n\t"
        "isync\n\t"
        "mtctr %1\n\t"
        "bctrl\n\t"
        "mr %0,3\n\t"
        : "=r"(r)
        : "b"(at)
        : "r3", "ctr", "lr", "memory");
    return (unsigned int)r;
}

int main(void)
{
    memset((void *)result, 0, sizeof(result));
    result[3] = (unsigned int)(unsigned long)code;

    result[0] = PROGRESS;
    result[1] = 1;
    CGOV_OUT_FILE_WRITE(result, sizeof(result));
    result[2] = sync_call(code);

    result[0] = DONE;
    result[1] = 0;
    cgov_write_frame(result, sizeof(result));
    return 0;
}
