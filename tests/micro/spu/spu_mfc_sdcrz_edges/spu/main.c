/* SPU program for spu_mfc_sdcrz_edges: one sdcrz of a size and a 64-bit
 * effective address the PPU names, on an SPU thread of a group with an
 * exception event.
 *
 * Arguments: arg1 = the 64-bit effective address; arg2 = the effective
 * address of the 16-byte report in its high word, and the sdcrz's size
 * in bytes in its low word. The start file passes main only arg0 to
 * arg2, so the report address shares arg2.
 *
 * An sdcrz that completes puts the report and exits the thread with
 * EXIT_DONE. The report holds EXIT_DONE, the size, and the first word of
 * the local-store data. An sdcrz the MFC refuses leaves the thread
 * waiting on its tag until the PPU terminates the group.
 */

#include <spu_intrinsics.h>
#include <spu_mfcio.h>
#include <sys/spu_thread.h>

#define TAG       1
#define SDCRZ     0x89
#define EXIT_DONE 0x600D
#define FILL      0xA5A5A5A5u

static volatile unsigned int line[128] __attribute__((aligned(128)));
static volatile unsigned int report[4] __attribute__((aligned(16)));

int main(unsigned long long arg0,
         unsigned long long arg_ea,
         unsigned long long arg_report_size)
{
    unsigned int eah = (unsigned int)(arg_ea >> 32);
    unsigned int eal = (unsigned int)arg_ea;
    unsigned int report_ea = (unsigned int)(arg_report_size >> 32);
    unsigned int size = (unsigned int)arg_report_size;
    int i;
    (void)arg0;

    for (i = 0; i < 128; i++)
        line[i] = FILL;
    /* The local-store address shares the effective address's offset in
     * its line, as a transfer's two addresses do. */
    spu_mfcdma64((void *)((char *)line + (eal & 0x7F)), eah, eal, size, TAG, SDCRZ);
    mfc_write_tag_mask(1u << TAG);
    mfc_read_tag_status_all();

    report[0] = EXIT_DONE;
    report[1] = size;
    report[2] = line[0];
    mfc_put((void *)report, report_ea, 16, TAG, 0, 0);
    mfc_write_tag_mask(1u << TAG);
    mfc_read_tag_status_all();

    spu_thread_exit(EXIT_DONE);
    return 0;
}
