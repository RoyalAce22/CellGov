/* PPU probe: a store into a read-write segment that starts 0x800 bytes
 * into a 64 KiB page that no other segment shares.
 *
 * The program links with a read-write segment that starts 0x800 bytes
 * into the page after the page of its read-only segment. The segment
 * holds one line of the program; every other read-write byte starts in
 * the page after that. The probe stores a word it has just read back to
 * the line, so the store changes no byte. A progress record naming the
 * step goes to the result file before the store, so a run that ends at
 * it leaves that record.
 *
 * Payload (big-endian u32 words):
 *   0  DONE ("STRD") once the store ran, PROGRESS ("PROG") in a
 *      progress record
 *   1  the step a progress record names: 1 the store (0 otherwise)
 *   2  the address of the line
 *   3..7  0
 */

#include <string.h>

#include <sys/process.h>
#include <sys/tty.h>

#include "cgov_out.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define WORDS 8
#define DONE     0x53545244u /* "STRD" */
#define PROGRESS 0x50524F47u /* "PROG" */

static volatile unsigned int result[WORDS] __attribute__((aligned(128)));
/* The read-write segment starts with this line, alone in its page: the
 * link script moves every other read-write byte to the next page. */
static volatile unsigned int rw_line[32]
    __attribute__((aligned(128), section(".cgov_shared"))) = {
    0x5EED0000u,
};

int main(void)
{
    volatile unsigned int *rw = rw_line;
    unsigned int word;

    memset((void *)result, 0, sizeof(result));
    result[2] = (unsigned int)(unsigned long)rw;

    result[0] = PROGRESS;
    result[1] = 1;
    CGOV_OUT_FILE_WRITE(result, sizeof(result));
    word = *rw;
    *rw = word;

    result[0] = DONE;
    result[1] = 0;
    cgov_write_frame(result, sizeof(result));
    return 0;
}
