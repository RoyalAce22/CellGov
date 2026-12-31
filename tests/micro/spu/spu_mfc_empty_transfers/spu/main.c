/* SPU program for spu_mfc_empty_transfers: one get, put, getl, putl or
 * sdcrz that the PPU names, on an SPU thread of a group with an
 * exception event.
 *
 * Arguments: arg1 = the 64-bit effective address of the case; arg2 = the
 * effective address of the 16-byte report in its high word, and the
 * case's control word in its low word. The start file passes main only
 * arg0 to arg2.
 *
 * Control word: bits 0 to 7 the MFC command, bits 8 to 15 the transfer
 * size of the case, bits 16 to 23 the form.
 *   form 0  a single transfer of the size at the address
 *   form 1  a list of one element of the size at the address
 *   form 2  a list of three elements: 16 bytes at the buffer, the size
 *           at the address, and 16 bytes at the buffer plus 16. The
 *           buffer is 128 bytes after the report.
 *   form 3  a list of no elements, whose high address word is that of
 *           the address
 *
 * A command that completes puts the report and exits the thread with
 * EXIT_DONE. The report holds EXIT_DONE, the control word, and words 0
 * and 4 of the local-store data. A command the MFC refuses leaves the
 * thread waiting on its tag until the PPU terminates the group.
 */

#include <spu_intrinsics.h>
#include <spu_mfcio.h>
#include <sys/spu_thread.h>

#define TAG       1
#define EXIT_DONE 0x600D
#define FILL      0xA5A50000u
#define WORDS     32

static volatile unsigned int data[WORDS] __attribute__((aligned(128)));
static volatile unsigned int list[6] __attribute__((aligned(128)));
static volatile unsigned int report[4] __attribute__((aligned(16)));

static void element(unsigned int at, unsigned int size, unsigned int eal)
{
    list[2 * at] = size;
    list[2 * at + 1] = eal;
}

int main(unsigned long long arg0,
         unsigned long long arg_ea,
         unsigned long long arg_report_control)
{
    unsigned int eah = (unsigned int)(arg_ea >> 32);
    unsigned int eal = (unsigned int)arg_ea;
    unsigned int report_ea = (unsigned int)(arg_report_control >> 32);
    unsigned int control = (unsigned int)arg_report_control;
    unsigned int command = control & 0xFF;
    unsigned int size = control >> 8 & 0xFF;
    unsigned int form = control >> 16 & 0xFF;
    unsigned int buffer = report_ea + 128;
    unsigned int low = eal;
    unsigned int i;
    (void)arg0;

    for (i = 0; i < WORDS; i++)
        data[i] = FILL + i;

    if (form != 0)
        low = (unsigned int)list;
    if (form == 1) {
        element(0, size, eal);
        size = 8;
    } else if (form == 2) {
        element(0, 16, buffer);
        element(1, size, eal);
        element(2, 16, buffer + 16);
        size = 24;
    } else if (form == 3) {
        size = 0;
    }

    spu_mfcdma64((void *)data, eah, low, size, TAG, command);
    mfc_write_tag_mask(1u << TAG);
    mfc_read_tag_status_all();

    report[0] = EXIT_DONE;
    report[1] = control;
    report[2] = data[0];
    report[3] = data[4];
    mfc_put((void *)report, report_ea, 16, TAG, 0, 0);
    mfc_write_tag_mask(1u << TAG);
    mfc_read_tag_status_all();

    spu_thread_exit(EXIT_DONE);
    return 0;
}
