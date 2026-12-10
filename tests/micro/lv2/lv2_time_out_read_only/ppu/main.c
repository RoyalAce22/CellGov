/* PPU probe: sys_time_get_current_time (sc 145) with one of its two
 * output words in the process's read-only data.
 *
 * The PSL1GHT link script places the read-only data in its own segment,
 * flags R and SPU read. The probe calls the syscall twice: A puts the
 * seconds word in the read-only data and the nanoseconds word in
 * writable storage, B the reverse. A progress record naming the step
 * goes to the result file before each call, so a run that ends inside a
 * call leaves that record.
 *
 * Payload (big-endian u32 words):
 *   0  DONE ("TMRO") once both calls returned, PROGRESS ("PROG") in a
 *      progress record
 *   1  the step a progress record names: 1 call A, 2 call B (0
 *      otherwise)
 *   2  call A's return code        3  call B's return code
 *   4  read-only word A high       5  read-only word A low, after A
 *   6  A's writable word high      7  A's writable word low (the
 *      nanoseconds, pre-filled 0xEE bytes)
 *   8  read-only word B high       9  read-only word B low, after B
 *  10  B's writable word high     11  B's writable word low (the
 *      seconds, pre-filled 0xEE bytes)
 *  12  the low 32 bits of read-only word A's address
 *  13  the low 32 bits of read-only word B's address
 *  14, 15  0
 * The read-only words hold 0x5EED000100000001 and 0x5EED000200000002
 * before the calls.
 */

#include <string.h>

#include <sys/process.h>
#include <sys/tty.h>

#include "cgov_lv2.h"
#include "cgov_out.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define WORDS 16
#define DONE     0x544D524Fu /* "TMRO" */
#define PROGRESS 0x50524F47u /* "PROG" */

#define EA(p) ((u64)(unsigned long)(const void *)(p))

static volatile unsigned int result[WORDS] __attribute__((aligned(128)));
static const unsigned long long ro_a __attribute__((aligned(128))) = 0x5EED000100000001ull;
static const unsigned long long ro_b __attribute__((aligned(8))) = 0x5EED000200000002ull;
static volatile unsigned long long rw_a __attribute__((aligned(8)));
static volatile unsigned long long rw_b __attribute__((aligned(8)));

static unsigned int hi(unsigned long long v) { return (unsigned int)(v >> 32); }
static unsigned int lo(unsigned long long v) { return (unsigned int)v; }

static void progress(unsigned int step)
{
    result[0] = PROGRESS;
    result[1] = step;
    CGOV_OUT_FILE_WRITE(result, sizeof(result));
}

int main(void)
{
    memset((void *)result, 0, sizeof(result));
    rw_a = 0xEEEEEEEEEEEEEEEEull;
    rw_b = 0xEEEEEEEEEEEEEEEEull;
    result[12] = (unsigned int)EA(&ro_a);
    result[13] = (unsigned int)EA(&ro_b);

    progress(1);
    result[2] = (unsigned int)sc(SYS_TIME_GET_CURRENT_TIME, EA(&ro_a), EA(&rw_a), 0, 0);
    result[4] = hi(*(volatile const unsigned long long *)&ro_a);
    result[5] = lo(*(volatile const unsigned long long *)&ro_a);
    result[6] = hi(rw_a);
    result[7] = lo(rw_a);

    progress(2);
    result[3] = (unsigned int)sc(SYS_TIME_GET_CURRENT_TIME, EA(&rw_b), EA(&ro_b), 0, 0);
    result[8] = hi(*(volatile const unsigned long long *)&ro_b);
    result[9] = lo(*(volatile const unsigned long long *)&ro_b);
    result[10] = hi(rw_b);
    result[11] = lo(rw_b);

    result[0] = DONE;
    result[1] = 0;
    cgov_write_frame(result, sizeof(result));
    return 0;
}
