/* SPU program for spu_rsx_control_block_getllar: one getllar of a line the PPU
 * names, on an SPU thread of a group with an exception event.
 *
 * Arguments: arg0 = the effective address; arg1 = the effective address
 * of the 32-byte report. The start file passes no further argument.
 *
 * The program zeroes its local-store line, runs the getllar, and reads
 * the atomic status. A command that completes puts the report and exits
 * the thread with EXIT_DONE. The report holds EXIT_DONE, the atomic
 * status, words 0 and 1 of the local-store line and words 16 to 19 (the
 * bytes 0x40 to 0x4F of the line). A command the MFC refuses leaves the
 * thread waiting until the PPU terminates the group.
 */

#include <spu_intrinsics.h>
#include <spu_mfcio.h>
#include <sys/spu_thread.h>

#define TAG       1
#define EXIT_DONE 0x600D

static volatile unsigned int line[32] __attribute__((aligned(128)));
static volatile unsigned int report[8] __attribute__((aligned(16)));

int main(unsigned long long arg_ea, unsigned long long arg_report)
{
    /* The PPU passes 32-bit addresses; only the low word of each
     * argument carries one. */
    unsigned long long ea = (unsigned int)arg_ea;
    unsigned int report_ea = (unsigned int)arg_report;
    unsigned int status;
    int i;

    for (i = 0; i < 32; i++)
        line[i] = 0;
    mfc_getllar((void *)line, ea, 0, 0);
    status = mfc_read_atomic_status();

    report[0] = EXIT_DONE;
    report[1] = status;
    report[2] = line[0];
    report[3] = line[1];
    report[4] = line[16];
    report[5] = line[17];
    report[6] = line[18];
    report[7] = line[19];
    mfc_put((void *)report, report_ea, 32, TAG, 0, 0);
    mfc_write_tag_mask(1u << TAG);
    mfc_read_tag_status_all();

    spu_thread_exit(EXIT_DONE);
    return 0;
}
