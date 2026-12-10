/* PPU probe: what does LV2 keep for a semaphore created with a negative
 * initial count under a positive maximum.
 *
 * sys_semaphore_create (90) with initial -1 and maximum 4 answers 0 on
 * the console. This probe reads what count the semaphore holds after
 * that, and how trywait (93), a timed wait (92) and post (94) move it.
 * No call here can park for long: the one wait has a timeout of
 * 1000 us, and the probe holds the only thread.
 *
 * Steps, one record each, in payload order:
 *    0  create(initial -1, maximum 4)  rc, id output written (1 or 0)
 *    1  get_value                      rc, value
 *    2  trywait                        rc, 0
 *    3  get_value                      rc, value
 *    4  wait(1000 us)                  rc, 0
 *    5  get_value                      rc, value
 *    6  post(1)                        rc, 0
 *    7  get_value                      rc, value
 *    8  trywait                        rc, 0
 *    9  get_value                      rc, value
 *   10  post(2)                        rc, 0
 *   11  get_value                      rc, value
 *   12  trywait                        rc, 0
 *   13  get_value                      rc, value
 *   14  post(4)                        rc, 0
 *   15  get_value                      rc, value
 *   16  destroy                        rc, 0
 *
 * Payload layout (144 bytes, big-endian):
 *   +0   u32 step that failed (0 = none; 1 = create)
 *   +4   u32 that step's return code
 *   +8   17 records of 8 bytes: u32 return code, u32 output word.
 * The value word of get_value is preset to 0xA5A5A5A5 before each
 * call, so a value the kernel did not write is visible.
 */

#include <string.h>

#include <sys/process.h>
#include <sys/tty.h>

#include "cgov_lv2.h"
#include "cgov_out.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define RECORDS     17
#define VALUE_FILL  0xA5A5A5A5u
#define ID_FILL     0xA5A5A5A5u
#define TIMEOUT_US  1000ULL

/* The 32-byte semaphore attribute block: protocol (u32) at 0, pshared
 * (u32) at 4, ipc_key (u64) at 8, flags (u32) at 16, a pad word at 20
 * and an 8-byte name at 24. Protocol 1 is FIFO; pshared 0x200 keeps
 * the semaphore private to this process. */
static const struct {
    unsigned int protocol;
    unsigned int pshared;
    unsigned long long ipc_key;
    unsigned int flags;
    unsigned int pad;
    char name[8];
} sem_attr __attribute__((aligned(8))) = { 1, 0x200, 0, 0, 0, "" };

struct Record {
    unsigned int rc;
    unsigned int out;
};

struct ProbeResult {
    unsigned int failed_step;
    unsigned int failed_rc;
    struct Record records[RECORDS];
};

static struct ProbeResult result __attribute__((aligned(128)));
static volatile unsigned int sem_id __attribute__((aligned(8)));
static volatile int value_out __attribute__((aligned(8)));

static void put(unsigned int i, s32 rc, unsigned int out)
{
    result.records[i].rc = (unsigned int)rc;
    result.records[i].out = out;
}

static void get_value(unsigned int i)
{
    s32 rc;
    value_out = (int)VALUE_FILL;
    rc = syscall2_s32(SYS_SEMAPHORE_GET_VALUE, sem_id,
                      (unsigned long)&value_out);
    put(i, rc, (unsigned int)value_out);
}

static void trywait(unsigned int i)
{
    put(i, syscall1_s32(SYS_SEMAPHORE_TRYWAIT, sem_id), 0);
}

static void post(unsigned int i, int count)
{
    put(i, syscall2_s32(SYS_SEMAPHORE_POST, sem_id, (u64)(s64)count), 0);
}

int main(void)
{
    s32 ret;

    memset(&result, 0, sizeof(result));

    sem_id = ID_FILL;
    ret = syscall4_s32(SYS_SEMAPHORE_CREATE, (unsigned long)&sem_id,
                       (unsigned long)&sem_attr, (u64)(s64)-1, (u64)(s64)4);
    put(0, ret, sem_id != ID_FILL);
    if (ret != 0) {
        result.failed_step = 1;
        result.failed_rc = (unsigned int)ret;
        cgov_write_frame(&result, sizeof(result));
        return 1;
    }

    get_value(1);
    trywait(2);
    get_value(3);
    put(4, syscall2_s32(SYS_SEMAPHORE_WAIT, sem_id, TIMEOUT_US), 0);
    get_value(5);
    post(6, 1);
    get_value(7);
    trywait(8);
    get_value(9);
    post(10, 2);
    get_value(11);
    trywait(12);
    get_value(13);
    post(14, 4);
    get_value(15);
    put(16, syscall1_s32(SYS_SEMAPHORE_DESTROY, sem_id), 0);

    cgov_write_frame(&result, sizeof(result));
    return 0;
}
