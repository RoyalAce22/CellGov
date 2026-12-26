/* PPU probe: how often the audio hardware takes a block.
 *
 * Opens one stereo port of 8 blocks through the firmware's audio
 * library, registers a notify event queue and starts the port. The
 * probe clears the port's buffer first, so the console plays silence. It
 * reads the time base after each of 512 notifications, then stops and
 * closes everything it opened.
 *
 * The frame is written after each step, so a run that stops names its
 * last finished step. No frame is written between the notifications.
 *
 * Payload layout (8576 bytes, big-endian u64 words):
 *   0   the last finished step
 *   1   time base frequency
 *   2   r3 of audioInit
 *   3   r3 of audioCreateNotifyEventQueue
 *   4   r3 of audioSetNotifyEventQueue
 *   5   r3 of audioPortOpen          6   the port number
 *   7   r3 of audioGetPortConfig     8   status   9  channels
 *   10  blocks                       11  port size in bytes
 *   12  r3 of audioPortStart
 *   13  time base before the start   14  time base after the start
 *   15  notifications received
 *   16  notifications whose four words differ from the first one's
 *   17  the r3 that ended the notifications early, or 0
 *   18  r3 of audioPortStop          19  r3 of audioRemoveNotifyEventQueue
 *   20  r3 of audioPortClose         21  r3 of sysEventQueueDestroy
 *   22  r3 of audioQuit
 *   24  the four words of each of the first 6 notifications
 *   48  for each notification, the time base and the port's read index
 */

#include <string.h>
#include <sys/event_queue.h>
#include <sys/process.h>
#include <sys/tty.h>
#include <audio/audio.h>

#include "cgov_lv2.h"
#include "cgov_out.h"
#include "cgov_ppu.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define EVENTS     512
#define WHOLE      6
#define WORDS      (48 + 2 * EVENTS)
#define TIMEOUT_US 1000000

static u64 result[WORDS] __attribute__((aligned(128)));

static void step(u64 number)
{
    result[0] = number;
    cgov_write_frame(result, sizeof(result));
}

static void take_events(sys_event_queue_t queue, const volatile u64 *read_index)
{
    sys_event_t first, event;
    unsigned i;
    s32 rc;

    memset(&first, 0, sizeof(first));
    for (i = 0; i < EVENTS; i++) {
        rc = sysEventQueueReceive(queue, &event, TIMEOUT_US);
        if (rc != 0) {
            result[17] = (u64)(u32)rc;
            break;
        }
        result[48 + 2 * i] = timebase();
        result[49 + 2 * i] = *read_index;
        if (i == 0)
            first = event;
        if (event.source != first.source || event.data_1 != first.data_1
            || event.data_2 != first.data_2 || event.data_3 != first.data_3)
            result[16]++;
        if (i < WHOLE) {
            result[24 + 4 * i] = event.source;
            result[25 + 4 * i] = event.data_1;
            result[26 + 4 * i] = event.data_2;
            result[27 + 4 * i] = event.data_3;
        }
        result[15] = i + 1;
    }
}

int main(void)
{
    sys_event_queue_t queue = 0;
    sys_ipc_key_t key = 0;
    audioPortParam param;
    audioPortConfig config;
    u32 port = 0;
    s32 queue_rc, set_rc, open_rc, config_rc, start_rc;

    result[1] = (u64)cgov_sc(SYS_TIME_GET_TIMEBASE_FREQUENCY, 0, 0, 0, 0, 0, 0, 0, 0);
    step(1);

    result[2] = (u64)(u32)audioInit();
    step(2);
    if (result[2] != 0)
        return 1;

    queue_rc = audioCreateNotifyEventQueue(&queue, &key);
    result[3] = (u64)(u32)queue_rc;
    step(3);

    set_rc = -1;
    if (queue_rc == 0)
        set_rc = audioSetNotifyEventQueue(key);
    result[4] = (u64)(u32)set_rc;
    step(4);

    memset(&param, 0, sizeof(param));
    param.numChannels = AUDIO_PORT_2CH;
    param.numBlocks = AUDIO_BLOCK_8;
    open_rc = audioPortOpen(&param, &port);
    result[5] = (u64)(u32)open_rc;
    result[6] = port;
    step(5);

    config_rc = -1;
    memset(&config, 0, sizeof(config));
    if (open_rc == 0)
        config_rc = audioGetPortConfig(port, &config);
    result[7] = (u64)(u32)config_rc;
    result[8] = config.status;
    result[9] = config.channelCount;
    result[10] = config.numBlocks;
    result[11] = config.portSize;
    step(6);

    start_rc = -1;
    if (set_rc == 0 && config_rc == 0) {
        memset((void *)(unsigned long)config.audioDataStart, 0, config.portSize);
        (void)sysEventQueueDrain(queue);
        result[13] = timebase();
        start_rc = audioPortStart(port);
        result[14] = timebase();
    }
    result[12] = (u64)(u32)start_rc;
    if (start_rc == 0) {
        take_events(queue, (const volatile u64 *)(unsigned long)config.readIndex);
        result[18] = (u64)(u32)audioPortStop(port);
    }
    step(7);

    if (set_rc == 0)
        result[19] = (u64)(u32)audioRemoveNotifyEventQueue(key);
    step(8);
    if (open_rc == 0)
        result[20] = (u64)(u32)audioPortClose(port);
    step(9);
    if (queue_rc == 0)
        result[21] = (u64)(u32)sysEventQueueDestroy(queue, 0);
    step(10);
    result[22] = (u64)(u32)audioQuit();
    step(11);
    return 0;
}
