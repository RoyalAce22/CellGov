/* PPU program: the smallest complete life of a program on the console.
 *
 * The shared start file calls main, main writes one short line of
 * printable ASCII ending in a single newline to TTY channel 0 with one
 * raw sys_tty_write (403), records that call's answers, writes its
 * result frame, and returns zero so that the start file ends the process
 * through sys_process_exit (22) and not through a fault or a timeout.
 *
 * The call takes a pointer to the count of bytes the kernel reports as
 * written. The program fills the doubleword at that pointer with
 * 0xFFFFFFFFFFFFFFFF first, a value no count of a 22-byte write can be,
 * so that a call that never writes the count is seen, and records the
 * whole doubleword afterwards: a kernel that stores a 32-bit count
 * leaves the count in w6 and the sentinel's low half in w7, and one that
 * stores a 64-bit count leaves 0 in w6 and the count in w7.
 *
 * No thread, SPU, RSX context or kernel object is created, so there is
 * nothing to destroy.
 *
 * Result layout (32 bytes, big-endian u32 words):
 *   w0: the first step that failed (0 = none)
 *       1 = the TTY write returned nonzero, w1 = that return code
 *       2 = it returned zero but did not report LINE_LEN bytes,
 *           w1 = the count it reported (the doubleword's low 32 bits
 *           when w6 is 0, else w6)
 *   w1: the failed step's return code (0 when no step failed)
 *   w2: sys_tty_write(0, line, LINE_LEN, &count)'s return code
 *   w3: the TTY channel the call wrote, as asked (0, the console)
 *   w4: LINE_LEN, the count of bytes the call asked to write
 *   w5: the sentinel word the program stored at the count pointer
 *       before the call (0xFFFFFFFF in both halves of the doubleword)
 *   w6: the high half of the doubleword at the count pointer after the
 *       call
 *   w7: its low half
 */

#include <string.h>

#include <sys/process.h>

#include "cgov_out.h"
#include "cgov_lv2.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define RESULT_BYTES 32

#define TTY_CHANNEL   0u
#define COUNT_SENTINEL 0xFFFFFFFFFFFFFFFFull

/* A few tens of bytes of printable ASCII with exactly one newline, at
 * the end. The payload holds the call's answers about it, not the text,
 * and the line reaches the TTY before the result frame does. */
static const char line[] = "lv2 tty write line ok\n";

#define LINE_LEN ((unsigned int)(sizeof(line) - 1))

static volatile unsigned int result_buf[RESULT_BYTES / 4] __attribute__((aligned(128)));

static volatile unsigned long long tty_count __attribute__((aligned(8)));

int main(void)
{
    unsigned long long count;
    unsigned int reported;
    s32 rc;

    memset((void *)result_buf, 0, sizeof(result_buf));

    /* Step 1: one TTY write of the line to the console channel. */
    tty_count = COUNT_SENTINEL;
    __sync_synchronize();
    rc = syscall4_s32(SYS_TTY_WRITE, TTY_CHANNEL,
                      (u64)(unsigned long)line, LINE_LEN,
                      (u64)(unsigned long)&tty_count);
    count = tty_count;

    result_buf[2] = (unsigned int)rc;
    result_buf[3] = TTY_CHANNEL;
    result_buf[4] = LINE_LEN;
    result_buf[5] = (unsigned int)(COUNT_SENTINEL >> 32);
    result_buf[6] = (unsigned int)(count >> 32);
    result_buf[7] = (unsigned int)count;

    reported = result_buf[6] != 0 ? result_buf[6] : result_buf[7];
    if (rc != 0) {
        result_buf[0] = 1;
        result_buf[1] = (unsigned int)rc;
    } else if (reported != LINE_LEN) {
        result_buf[0] = 2;
        result_buf[1] = reported;
    }

    /* Step 2: the result frame, after the line on the same channel. */
    cgov_write_frame(result_buf, RESULT_BYTES);

    /* Step 3: the normal end, through the start file's sys_process_exit. */
    return 0;
}
