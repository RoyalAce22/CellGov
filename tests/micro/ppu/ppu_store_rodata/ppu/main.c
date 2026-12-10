/* PPU probe: a store into the process's read-only data segment.
 *
 * The probe reads the first word of a line of its read-only data and
 * stores the same word back, so the store changes no byte. The PSL1GHT
 * link script places the read-only data in its own segment, with flags
 * R and SPU read. A progress record naming the step goes to the result
 * file first, so a run that ends at the store leaves that record.
 *
 * Payload (big-endian u32 words):
 *   0  DONE ("STRD") once the store ran, PROGRESS ("PROG") in a
 *      progress record
 *   1  the step a progress record names (0 otherwise)
 *   2  the word read, and stored back
 *   3  the low 32 bits of the word's address
 *   4..7  0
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
static const unsigned int ro_line[32] __attribute__((aligned(128))) = {
    0x5EED0001u, 0x5EED0001u,
};

int main(void)
{
    volatile unsigned int *at = (volatile unsigned int *)ro_line;
    unsigned int word;

    memset((void *)result, 0, sizeof(result));
    word = *at;
    result[2] = word;
    result[3] = (unsigned int)(unsigned long)at;

    result[0] = PROGRESS;
    result[1] = 1;
    CGOV_OUT_FILE_WRITE(result, sizeof(result));
    *at = word;

    result[0] = DONE;
    result[1] = 0;
    cgov_write_frame(result, sizeof(result));
    return 0;
}
