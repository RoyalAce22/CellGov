/* PPU probe: a store into the page of the process's read-only data
 * segment, past the segment's end, when that segment is the highest in
 * the program.
 *
 * The PSL1GHT link script places the read-only data in its own segment,
 * flags R and SPU read, at the start of a 64 KiB page, and the
 * uninitialized data in a segment above it. This program keeps all of
 * its variables in initialized data, so the link leaves no uninitialized
 * data segment and the read-only data is the highest segment. The probe
 * loads a word at offset 0xFF80u of the page, and stores the same word
 * back, so the store changes no byte. A progress record naming the step
 * goes to the result file before the load and again before the store, so
 * a run that ends at either leaves that record.
 *
 * Payload (big-endian u32 words):
 *   0  DONE ("STRD") once the store ran, PROGRESS ("PROG") in a
 *      progress record
 *   1  the step a progress record names: 1 the load, 2 the store (0
 *      otherwise)
 *   2  the word read, and stored back
 *   3  the low 32 bits of the word's address
 *   4..7  0
 */

#include <sys/process.h>
#include <sys/tty.h>

#include "cgov_out.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define WORDS 8
#define DONE     0x53545244u /* "STRD" */
#define PROGRESS 0x50524F47u /* "PROG" */
#define PAGE_64K 0x10000ul
#define TAIL_OFFSET 0xFF80u

static volatile unsigned int result[WORDS]
    __attribute__((aligned(128), section(".ppu_data"))) = { 1 };
static const unsigned int ro_line[32] __attribute__((aligned(128))) = {
    0x5EED0001u, 0x5EED0001u,
};

int main(void)
{
    unsigned long page = (unsigned long)ro_line & ~(PAGE_64K - 1);
    volatile unsigned int *at = (volatile unsigned int *)(page + TAIL_OFFSET);
    unsigned int word;
    int i;

    for (i = 0; i < WORDS; i++)
        result[i] = 0;
    result[3] = (unsigned int)(unsigned long)at;

    result[0] = PROGRESS;
    result[1] = 1;
    CGOV_OUT_FILE_WRITE(result, sizeof(result));
    word = *at;
    result[2] = word;

    result[0] = PROGRESS;
    result[1] = 2;
    CGOV_OUT_FILE_WRITE(result, sizeof(result));
    *at = word;

    result[0] = DONE;
    result[1] = 0;
    cgov_write_frame(result, sizeof(result));
    return 0;
}
