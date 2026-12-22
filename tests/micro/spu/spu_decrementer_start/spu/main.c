/* SPU program for spu_decrementer_start: the decrementer and the Tm
 * event at the start of a thread.
 *
 * Arguments: arg0 = how to leave the SPE; arg1 = EA of the 32-byte
 * record.
 *
 * The record:
 *   +0  the decrementer at main's entry
 *   +4  the decrementer read again at once
 *   +8  the event mask the thread starts with
 *   +12 the SPU_RdEventStat count with only Tm enabled
 *   +16 the status read when +12 is not 0 (else 0)
 *   +20 the decrementer after a short spin
 *   +24 a control: the count with only Tm enabled, after a decrementer
 *       written 1 passed zero with the mask clear
 *   +28 the status read when +24 is not 0 (else 0)
 */

#include <spu_intrinsics.h>
#include <spu_mfcio.h>
#include <sys/spu_thread.h>

#define SPIN    (1u << 12)
#define TAG_OUT 5

/* arg0: the state the thread leaves for the next one on its SPE. */
#define LEAVE_TM_PENDING 0
#define LEAVE_ODD_COUNT  1
#define LEAVE_STOPPED    2

#define ODD_COUNT 0x12345678u

static unsigned int record[8] __attribute__((aligned(128)));

static void spin(void)
{
    unsigned int i;
    for (i = 0; i < SPIN; i++)
        __asm__ volatile ("nop");
}

static void quiet(void)
{
    spu_write_event_mask(0);
    spu_write_event_ack(0xFFFFFFFFu);
}

/* The Tm count with only Tm enabled in *count; the status in *status. */
static void read_tm(unsigned int *count, unsigned int *status)
{
    spu_write_event_mask(MFC_DECREMENTER_EVENT);
    *count = spu_stat_event_status();
    *status = *count != 0 ? spu_read_event_status() : 0;
}

/* Run the decrementer past zero with the mask clear. */
static void pass_zero(void)
{
    quiet();
    spu_write_decrementer(1);
    spin();
}

int main(unsigned long long leave,
         unsigned long long argp,
         unsigned long long envp)
{
    (void)envp;

    /* The start values, before anything else runs. */
    record[0] = spu_read_decrementer();
    record[1] = spu_read_decrementer();
    record[2] = spu_readch(SPU_RdEventMask);
    read_tm(&record[3], &record[4]);
    spin();
    record[5] = spu_read_decrementer();

    pass_zero();
    read_tm(&record[6], &record[7]);
    quiet();

    mfc_put(record, argp, sizeof(record), TAG_OUT, 0, 0);
    mfc_write_tag_mask(1u << TAG_OUT);
    mfc_read_tag_status_all();

    switch ((unsigned int)leave) {
    case LEAVE_TM_PENDING:
        pass_zero();
        break;
    case LEAVE_ODD_COUNT:
        spu_write_decrementer(ODD_COUNT);
        break;
    case LEAVE_STOPPED:
        /* An acknowledged Tm with the mask clear stops the count. */
        spu_write_decrementer(ODD_COUNT);
        quiet();
        break;
    default:
        break;
    }
    spu_thread_exit(0);
    return 0;
}
