/* PPU program: the clocks and the unit masks that lv1 keeps in the
 * driver-info block of a game's RSX context.
 *
 * The driver-info block starts 0x100000 bytes below label 0's address,
 * and rsx_window_block_end shows 0x4000 bytes of storage behind it. lv1
 * writes the block when it allocates the context. The program brings a
 * context up through libgcm and loads aligned words of the block. It
 * sends no RSX method, makes no raw RSX system call and writes nothing
 * to the block. It writes a result frame before the first load of the
 * block, so a run that stops there leaves the progress status.
 *
 * Output layout (TTY payload = CGOV magic + 32 bytes, 8 big-endian
 * words):
 *    0  status    0 = the run ended; 0x8000 = the run stopped in the
 *                 loads; 0x100 = the host allocation failed; 0x80 =
 *                 rsxInit failed (word 1 holds its error); 0x40 = no
 *                 label address
 *    1  detail    the error of rsxInit, else 0
 *    2  +0x00     the driver version (0x211 expected)
 *    3  +0x0C     the hardware channel (1 expected)
 *    4  +0x10     the core clock in Hz
 *    5  +0x14     the memory clock in Hz
 *    6  +0x28     byte 0: the count of bits set in the first mask of
 *                 word 7; byte 1: four times the count of the second
 *    7  +0x2B64   the high half: the first unit mask (9 bits); the next
 *                 byte: the second unit mask (8 bits)
 */

#include <sys/memory.h>
#include <sys/process.h>
#include <sys/tty.h>
#include <rsx/gcm_sys.h>
#include <rsx/rsx.h>

#include "cgov_out.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define HOST_SIZE  (1024 * 1024)
#define CMD_SIZE   0x10000

#define DRIVER_INFO_BELOW_LABEL0 0x100000ul

#define STATUS_ALLOC_FAILED  0x100u
#define STATUS_INIT_FAILED   0x80u
#define STATUS_NO_LABEL      0x40u
#define STATUS_PROGRESS      0x8000u

#define WORDS 6

static const unsigned int offsets[WORDS] = {
    0x00, 0x0C, 0x10, 0x14, 0x28, 0x2B64,
};

struct TestResult {
    unsigned int status;
    unsigned int detail;
    unsigned int word[WORDS];
};

static struct TestResult result;
static gcmContextData *context;

static int end(unsigned int status, unsigned int detail)
{
    result.status = status;
    result.detail = detail;
    cgov_write_frame(&result, sizeof(result));
    return (int)status;
}

int main(void)
{
    sys_mem_addr_t host = 0;
    unsigned long label0;
    unsigned int i;
    s32 init;

    if (sysMemoryAllocate(HOST_SIZE, SYS_MEMORY_PAGE_SIZE_1M, &host) != 0)
        return end(STATUS_ALLOC_FAILED, 0);
    init = rsxInit(&context, CMD_SIZE, HOST_SIZE, (void *)(unsigned long)host);
    if (init != 0)
        return end(STATUS_INIT_FAILED, (unsigned int)init);
    label0 = (unsigned long)gcmGetLabelAddress(0);
    if (label0 == 0)
        return end(STATUS_NO_LABEL, 0);

    (void)end(STATUS_PROGRESS, 0);
    for (i = 0; i < WORDS; i++)
        result.word[i] = *(volatile unsigned int *)(label0 - DRIVER_INFO_BELOW_LABEL0
                                                    + offsets[i]);
    return end(0, 0);
}
