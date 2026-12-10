/* SPU program for spu_mfc_getllar_unmapped: one MFC command on a line or
 * two the PPU names, on an SPU thread of a group with an exception
 * event.
 *
 * Arguments: arg1 = the effective address; arg2 = the effective address
 * of the 16-byte report in its high word, and in its low word the
 * command in the low byte and the transfer's length in bytes above it:
 * command 0 a put of words of 0xA5A5A5A5, 1 a get, 2 a getllar of one
 * 128-byte line. The start file passes main only arg0 to arg2, so the
 * report address shares arg2.
 *
 * A command that completes puts the report and exits the thread with
 * EXIT_DONE. The report holds EXIT_DONE, the command, and the first two
 * words of the local-store line. A command the MFC refuses leaves the
 * thread waiting until the PPU terminates the group.
 */

#include <spu_intrinsics.h>
#include <spu_mfcio.h>
#include <sys/spu_thread.h>

#define TAG       1
#define EXIT_DONE 0x600D
#define FILL      0xA5A5A5A5u

static volatile unsigned int line[64] __attribute__((aligned(128)));
static volatile unsigned int report[4] __attribute__((aligned(16)));

int main(unsigned long long arg0,
         unsigned long long arg_ea,
         unsigned long long arg_report_command)
{
    /* The PPU passes 32-bit addresses; only the low word of arg1
     * carries one. */
    unsigned long long ea = (unsigned int)arg_ea;
    unsigned int report_ea = (unsigned int)(arg_report_command >> 32);
    unsigned int command = (unsigned int)arg_report_command & 0xFF;
    unsigned int length = ((unsigned int)arg_report_command >> 8) & 0xFFFF;
    int i;
    (void)arg0;

    if (command == 0) {
        for (i = 0; i < 64; i++)
            line[i] = FILL;
        mfc_put((void *)line, ea, length, TAG, 0, 0);
        mfc_write_tag_mask(1u << TAG);
        mfc_read_tag_status_all();
    } else if (command == 1) {
        for (i = 0; i < 64; i++)
            line[i] = 0;
        mfc_get((void *)line, ea, length, TAG, 0, 0);
        mfc_write_tag_mask(1u << TAG);
        mfc_read_tag_status_all();
    } else {
        for (i = 0; i < 64; i++)
            line[i] = 0;
        mfc_getllar((void *)line, ea, 0, 0);
        mfc_read_atomic_status();
    }

    report[0] = EXIT_DONE;
    report[1] = command;
    report[2] = line[0];
    report[3] = line[1];
    mfc_put((void *)report, report_ea, 16, TAG, 0, 0);
    mfc_write_tag_mask(1u << TAG);
    mfc_read_tag_status_all();

    spu_thread_exit(EXIT_DONE);
    return 0;
}
