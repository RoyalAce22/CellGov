/* SPU program for spu_mfc_put_forms_rodata: one write command on a line
 * the PPU names, on an SPU thread of a group with an exception event.
 *
 * Arguments: arg1 = the effective address; arg2 = the effective address
 * of the 16-byte report in its high word, and the command in its low
 * word:
 *   0 putr   1 putb   2 putf   3 putrb   4 putrf
 *   5 putl, a list of one 128-byte element
 *   6 sndsig, four bytes
 *   7 getllar, then putllc of the line
 *   8 putlluc
 *   9 putqlluc
 * Each writes a line of 0xA5A5A5A5 words. The start file passes main
 * only arg0 to arg2, so the report address shares arg2.
 *
 * A command that completes puts the report and exits the thread with
 * EXIT_DONE. The report holds EXIT_DONE, the command, the first word of
 * the local-store line, and the atomic status for cases 7 and 8 (the
 * line's second word for the others). A command the MFC refuses leaves
 * the thread waiting until the PPU terminates the group.
 */

#include <spu_intrinsics.h>
#include <spu_mfcio.h>
#include <sys/spu_thread.h>

#define TAG       1
#define EXIT_DONE 0x600D
#define FILL      0xA5A5A5A5u

static volatile unsigned int line[32] __attribute__((aligned(128)));
static volatile unsigned int report[4] __attribute__((aligned(16)));
static mfc_list_element_t list[1] __attribute__((aligned(8)));

static const unsigned int FORMS[5] = {
    MFC_PUTR_CMD, MFC_PUTB_CMD, MFC_PUTF_CMD, MFC_PUTRB_CMD, MFC_PUTRF_CMD,
};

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
        line[i] = FILL;

    if (command < 5) {
        spu_mfcdma64((void *)line, mfc_ea2h(ea), mfc_ea2l(ea), 128, TAG,
                     MFC_CMD_WORD(0, 0, FORMS[command]));
        mfc_write_tag_mask(1u << TAG);
        mfc_read_tag_status_all();
    } else if (command == 5) {
        list[0].notify = 0;
        list[0].size = 128;
        list[0].eal = (unsigned int)ea;
        mfc_putl((void *)line, ea, list, sizeof(list), TAG, 0, 0);
        mfc_write_tag_mask(1u << TAG);
        mfc_read_tag_status_all();
    } else if (command == 6) {
        mfc_sndsig((void *)line, ea, TAG, 0, 0);
        mfc_write_tag_mask(1u << TAG);
        mfc_read_tag_status_all();
    } else if (command == 7) {
        mfc_getllar((void *)line, ea, 0, 0);
        (void)mfc_read_atomic_status();
        line[0] = FILL;
        line[1] = FILL;
        mfc_putllc((void *)line, ea, 0, 0);
        status = mfc_read_atomic_status();
    } else if (command == 8) {
        mfc_putlluc((void *)line, ea, 0, 0);
        status = mfc_read_atomic_status();
    } else {
        mfc_putqlluc((void *)line, ea, TAG, 0, 0);
        mfc_write_tag_mask(1u << TAG);
        mfc_read_tag_status_all();
    }

    report[0] = EXIT_DONE;
    report[1] = command;
    report[2] = line[0];
    report[3] = command == 7 || command == 8 ? status : line[1];
    mfc_put((void *)report, report_ea, 16, TAG, 0, 0);
    mfc_write_tag_mask(1u << TAG);
    mfc_read_tag_status_all();

    spu_thread_exit(EXIT_DONE);
    return 0;
}
