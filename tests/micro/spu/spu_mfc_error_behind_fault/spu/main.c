/* SPU program for spu_mfc_error_behind_fault: up to two DMA commands on
 * an SPU thread of a group with an exception event.
 *
 * Arguments: arg1 = the effective address that the first command puts
 * to; arg2 = the effective address of the 128-byte report line in its
 * high word, and the case word in its low word. The target of the second
 * command is the line behind the report line. The start file passes
 * main only arg0 to arg2.
 *
 * The case word:
 *   bits 0-3   the second command:
 *     0  none
 *     1  put, tag 1, 16 bytes, with an effective address that differs
 *        from the local-store address in its low four bits
 *     2  the same as a putf
 *     3  the same as a putb
 *     4  a barrier command, then the put of kind 1 with tag 2
 *     5  a barrier command, then an aligned put with the tag word 0x21
 *   bit 4      set: the first command is a put of 128 bytes, tag 1
 *   bit 5      set: wait DELAY between the first and the second command
 *   bit 6      set: the first command puts 16 KiB
 *
 * After the second command the SPU waits DELAY, reads the free slots of
 * the command queue and the status of all tag groups, and stores the
 * report with a putlluc, which waits for no queued command. It then
 * waits for tags 1 and 2, stores the report again with EXIT_DONE and
 * exits. The report holds REPORTED or EXIT_DONE, the case word, the free
 * slots and the tag status.
 */

#include <spu_intrinsics.h>
#include <spu_mfcio.h>
#include <sys/spu_thread.h>

#define TAG       1
#define TAG_TWO   2
#define TAG_BAD   0x21
#define REPORTED  0x4EB0u
#define EXIT_DONE 0x600Du
#define FILL      0xA5A5A5A5u
#define LONG_PUT  0x4000u
/* About 1 ms of the decrementer. */
#define DELAY     79800u

#define KIND(word)  ((word) & 0xFu)
#define FIRST(word) ((word) & 0x10u)
#define LATE(word)  ((word) & 0x20u)
#define LONG(word)  ((word) & 0x40u)

static volatile unsigned int source[LONG_PUT / 4] __attribute__((aligned(128)));
static volatile unsigned int report[32] __attribute__((aligned(128)));

static void wait_delay(void)
{
    unsigned int start = spu_read_decrementer();
    while (start - spu_read_decrementer() < DELAY) { }
}

static void store_report(unsigned int ea)
{
    mfc_putlluc((void *)report, ea, 0, 0);
    mfc_read_atomic_status();
}

int main(unsigned long long arg0,
         unsigned long long arg_ea,
         unsigned long long arg_report_case)
{
    unsigned int first_ea = (unsigned int)arg_ea;
    unsigned int report_ea = (unsigned int)(arg_report_case >> 32);
    unsigned int target_ea = report_ea + 128;
    unsigned int word = (unsigned int)arg_report_case;
    unsigned int i;
    (void)arg0;

    for (i = 0; i < LONG_PUT / 4; i++)
        source[i] = FILL;
    spu_write_decrementer(0x7FFFFFFF);

    if (FIRST(word))
        mfc_put((void *)source, first_ea, LONG(word) ? LONG_PUT : 128, TAG, 0, 0);
    if (LATE(word))
        wait_delay();

    switch (KIND(word)) {
    case 1:
        mfc_put((void *)source, target_ea + 4, 16, TAG, 0, 0);
        break;
    case 2:
        mfc_putf((void *)source, target_ea + 4, 16, TAG, 0, 0);
        break;
    case 3:
        mfc_putb((void *)source, target_ea + 4, 16, TAG, 0, 0);
        break;
    case 4:
        mfc_barrier(TAG_TWO);
        mfc_put((void *)source, target_ea + 4, 16, TAG_TWO, 0, 0);
        break;
    case 5:
        mfc_barrier(TAG_TWO);
        mfc_put((void *)source, target_ea, 16, TAG_BAD, 0, 0);
        break;
    default:
        break;
    }
    wait_delay();

    report[0] = REPORTED;
    report[1] = word;
    report[2] = mfc_stat_cmd_queue();
    mfc_write_tag_mask(0xFFFFFFFFu);
    report[3] = mfc_read_tag_status_immediate();
    store_report(report_ea);

    mfc_write_tag_mask((1u << TAG) | (1u << TAG_TWO));
    mfc_read_tag_status_all();
    report[0] = EXIT_DONE;
    store_report(report_ea);

    spu_thread_exit(EXIT_DONE);
    return 0;
}
