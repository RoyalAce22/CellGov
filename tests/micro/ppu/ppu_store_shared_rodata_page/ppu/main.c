/* PPU probe: stores into the three kinds of bytes of a 64 KiB page that
 * holds a read-only segment and a read-write segment.
 *
 * The program links with its read-write segment starting 0x800 bytes
 * into the page that holds its read-only segment, which is smaller than
 * 0x400 bytes. The probe stores a word it has just read back to three
 * addresses of that page, so no store changes a byte: a line of the
 * read-write segment, the line at offset 0x400 between the two
 * segments (read first), and a line of the read-only segment. A
 * progress record naming the step goes to the result file before each
 * access, so a run that ends at one leaves that record.
 *
 * Payload (big-endian u32 words):
 *   0  DONE ("STRD") once every store ran, PROGRESS ("PROG") in a
 *      progress record
 *   1  the step a progress record names: 1 the store to the read-write
 *      line, 2 the load at offset 0x400, 3 the store there, 4 the store
 *      to the read-only line (0 otherwise)
 *   2  the address of the read-write line
 *   3  the address at offset 0x400
 *   4  the address of the read-only line
 *   5..7  0
 */

#include <string.h>

#include <sys/process.h>
#include <sys/tty.h>

#include "cgov_out.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define WORDS 8
#define DONE     0x53545244u /* "STRD" */
#define PROGRESS 0x50524F47u /* "PROG" */
#define PAGE_64K 0x10000ul

static volatile unsigned int result[WORDS] __attribute__((aligned(128)));
/* The read-write segment starts with this line, alone in the shared page:
 * the link script moves every other read-write byte to the next page. */
static volatile unsigned int rw_line[32]
    __attribute__((aligned(128), section(".cgov_shared"))) = {
    0x5EED0000u,
};
static const unsigned int ro_line[32] __attribute__((aligned(128))) = {
    0x5EED0001u, 0x5EED0001u,
};

static void progress(unsigned int step)
{
    result[0] = PROGRESS;
    result[1] = step;
    CGOV_OUT_FILE_WRITE(result, sizeof(result));
}

int main(void)
{
    unsigned long page = (unsigned long)ro_line & ~(PAGE_64K - 1);
    volatile unsigned int *rw = rw_line;
    volatile unsigned int *gap = (volatile unsigned int *)(page + 0x400);
    volatile unsigned int *ro = (volatile unsigned int *)ro_line;
    unsigned int word;

    memset((void *)result, 0, sizeof(result));
    result[2] = (unsigned int)(unsigned long)rw;
    result[3] = (unsigned int)(unsigned long)gap;
    result[4] = (unsigned int)(unsigned long)ro;

    progress(1);
    word = *rw;
    *rw = word;

    progress(2);
    word = *gap;

    progress(3);
    *gap = word;

    progress(4);
    word = *ro;
    *ro = word;

    result[0] = DONE;
    result[1] = 0;
    cgov_write_frame(result, sizeof(result));
    return 0;
}
