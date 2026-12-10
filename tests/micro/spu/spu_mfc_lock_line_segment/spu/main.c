/* SPU program for spu_mfc_lock_line_segment: one lock-line command on a
 * line the PPU names, on an SPU thread of a group with an exception
 * event.
 *
 * Arguments: arg1 = the effective address of the line; arg2 = the
 * effective address of the 16-byte report in its high word, and the
 * command in its low word:
 *   0 putllc, sent with no earlier getllar
 *   1 putlluc
 *   2 putqlluc
 *   3 getllar
 * A put writes words of 0xA5A5A5A5; a getllar reads the line into the
 * local store. The start file passes main only arg0 to arg2, so the
 * report address shares arg2.
 *
 * A command that completes puts the report and exits the thread with
 * EXIT_DONE. The report holds EXIT_DONE, the command, the first word of
 * the local-store line, and the atomic status (0 for the putqlluc, which
 * gives none). A command the MFC refuses leaves the thread waiting until
 * the PPU terminates the group.
 */

#include <spu_intrinsics.h>
#include <spu_mfcio.h>
#include <sys/spu_thread.h>

#define TAG       1
#define EXIT_DONE 0x600D
#define FILL      0xA5A5A5A5u

static volatile unsigned int line[32] __attribute__((aligned(128)));
static volatile unsigned int report[4] __attribute__((aligned(16)));

int main(unsigned long long arg0,
         unsigned long long arg_ea,
         unsigned long long arg_report_command)
{
    /* The PPU passes 32-bit addresses; only the low word of arg1
     * carries one. */
    unsigned long long ea = (unsigned int)arg_ea;
    unsigned int report_ea = (unsigned int)(arg_report_command >> 32);
    unsigned int command = (unsigned int)arg_report_command;
    unsigned int status = 0;
    int i;
    (void)arg0;

    for (i = 0; i < 32; i++)
        line[i] = command == 3 ? 0 : FILL;

    if (command == 0) {
        mfc_putllc((void *)line, ea, 0, 0);
        status = mfc_read_atomic_status();
    } else if (command == 1) {
        mfc_putlluc((void *)line, ea, 0, 0);
        status = mfc_read_atomic_status();
    } else if (command == 2) {
        mfc_putqlluc((void *)line, ea, TAG, 0, 0);
        mfc_write_tag_mask(1u << TAG);
        mfc_read_tag_status_all();
    } else {
        mfc_getllar((void *)line, ea, 0, 0);
        status = mfc_read_atomic_status();
    }

    report[0] = EXIT_DONE;
    report[1] = command;
    report[2] = line[0];
    report[3] = status;
    mfc_put((void *)report, report_ea, 16, TAG, 0, 0);
    mfc_write_tag_mask(1u << TAG);
    mfc_read_tag_status_all();

    spu_thread_exit(EXIT_DONE);
    return 0;
}
