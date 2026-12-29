/* SPU program for spu_event_repeat: whether the SPU_RdEventStat count
 * goes back to 1 for an enabled event that is still pending.
 *
 * Arguments: arg1 (argp) = EA of the 80-byte result block.
 *
 * Each phase raises an enabled event and reads the event status, which
 * takes the count to 0. Then it does its own second action. Its 16-byte
 * record holds:
 *   +0  the first status read (0 when the count never rose)
 *   +4  the count after that read
 *   +8  the count after the second action, polled at most MAX_POLLS
 *       times until it rises
 *   +12 the status read then (0 when +8 is 0)
 *
 * The second action of each phase:
 *   0  a second Ms event with no acknowledgment
 *   1  an acknowledgment, then a second Ms event
 *   2  a write of the same event mask
 *   3  a write of the event mask with Tm enabled too
 *   4  a second Tm event with no acknowledgment (the first is Tm too)
 */

#include <spu_intrinsics.h>
#include <spu_mfcio.h>
#include <sys/spu_thread.h>

#define MAX_POLLS 1000000u
#define PHASES    5
#define TAG_OUT   5

#define MS MFC_MULTI_SRC_SYNC_EVENT
#define TM MFC_DECREMENTER_EVENT

static unsigned int records[PHASES][4] __attribute__((aligned(128)));

static void quiet(void)
{
    spu_write_event_mask(0);
    spu_write_event_ack(0xFFFFFFFFu);
}

/* Poll the event count until it rises; return the last count. */
static unsigned int poll_count(void)
{
    unsigned int n = 0;
    while (spu_stat_event_status() == 0 && n < MAX_POLLS)
        n++;
    return spu_stat_event_status();
}

static void first(unsigned int *record)
{
    record[0] = poll_count() != 0 ? spu_read_event_status() : 0;
    record[1] = spu_stat_event_status();
}

static void second(unsigned int *record)
{
    record[2] = poll_count();
    record[3] = record[2] != 0 ? spu_read_event_status() : 0;
}

static void raise_ms(void)
{
    mfc_write_multi_src_sync_request();
}

static void raise_tm(void)
{
    spu_write_decrementer(1000);
}

int main(unsigned long long spe_id,
         unsigned long long argp,
         unsigned long long envp)
{
    (void)spe_id;
    (void)envp;

    /* 0: Ms again with no acknowledgment */
    quiet();
    spu_write_event_mask(MS);
    raise_ms();
    first(records[0]);
    raise_ms();
    second(records[0]);

    /* 1: Ms again, acknowledged */
    quiet();
    spu_write_event_mask(MS);
    raise_ms();
    first(records[1]);
    spu_write_event_ack(MS);
    raise_ms();
    second(records[1]);

    /* 2: the same mask again */
    quiet();
    spu_write_event_mask(MS);
    raise_ms();
    first(records[2]);
    spu_write_event_mask(MS);
    second(records[2]);

    /* 3: a mask that also enables an event that is not pending */
    quiet();
    spu_write_event_mask(MS);
    raise_ms();
    first(records[3]);
    spu_write_event_mask(MS | TM);
    second(records[3]);

    /* 4: Tm again with no acknowledgment */
    quiet();
    spu_write_event_mask(TM);
    raise_tm();
    first(records[4]);
    raise_tm();
    second(records[4]);

    quiet();
    mfc_put(records, argp, sizeof(records), TAG_OUT, 0, 0);
    mfc_write_tag_mask(1u << TAG_OUT);
    mfc_read_tag_status_all();

    spu_thread_exit(0);
    return 0;
}
