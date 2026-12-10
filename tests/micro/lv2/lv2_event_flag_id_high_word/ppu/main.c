/* PPU probe: does sys_event_flag_wait (85) or sys_event_flag_trywait (86)
 * name the flag by the low word of the id register, or refuse a
 * register whose high word is set.
 *
 * Each case is one raw `sc` with r3 = the id register, r4 = bits (1),
 * r5 = mode (AND, 0x01), r6 = &result and, for 85, r7 = timeout
 * (100000 us). The live flag holds bit 1, so a call that names it by the
 * low word is satisfied at once and no case can park. The result word is
 * filled with 0xDEADBEEFCAFEF00D before the call, so the payload shows
 * whether the call stored through it. The mode clears nothing, so the
 * flag keeps its value across the cases.
 *
 * Steps:
 *   1. sys_event_flag_create (82) one flag, init bits 1.
 *   2. Run the four cases below, two per syscall.
 *   3. sys_event_flag_destroy (83) the flag.
 *
 * Cases, in payload order, for 85 and then for 86:
 *   0  id register 0x0000000100000000 | id  (bit 32 set)
 *   1  id register 0xFFFFFFFF00000000 | id  (every high bit set)
 *
 * Payload layout (72 bytes, big-endian):
 *   +0   u32 step that failed (0 = none; 1 = create, 3 = destroy)
 *   +4   u32 that step's return code
 *   +8   4 records of 16 bytes, case i of syscall 85 at 8 + 16*i and
 *        case i of syscall 86 at 8 + 16*(2+i):
 *          +0 u32 return code
 *          +4 u32 zero
 *          +8 u64 the result word after the call
 */

#include <string.h>

#include <sys/process.h>
#include <sys/tty.h>

#include "cgov_lv2.h"
#include "cgov_out.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define RESULT_FILL 0xDEADBEEFCAFEF00DULL
#define TIMEOUT_US  100000ULL
#define MODE_AND    0x01ULL

#define CASES 2

/* sys_event_flag_attribute_t: protocol@0 u32, pshared@4 u32,
 * ipc_key@8 u64, flags@16 s32, type@20 s32, name@24; FIFO, private to
 * this process, one waiter. */
static const struct {
    unsigned int protocol;
    unsigned int pshared;
    unsigned long long ipc_key;
    unsigned int flags;
    unsigned int type;
    char name[8];
} flag_attr __attribute__((aligned(8))) = { 1, 0x200, 0, 0, 0x10000, "" };

static const unsigned long long high_words[CASES] = {
    0x0000000100000000ULL,
    0xFFFFFFFF00000000ULL,
};

struct CaseRecord {
    unsigned int rc;
    unsigned int zero;
    unsigned long long result;
};

struct ProbeResult {
    unsigned int failed_step;
    unsigned int failed_rc;
    struct CaseRecord records[2 * CASES];
};

static struct ProbeResult result __attribute__((aligned(128)));
static unsigned int flag_id __attribute__((aligned(8)));
static volatile unsigned long long result_word __attribute__((aligned(8)));

static int __attribute__((noinline)) fail(unsigned int step, int rc)
{
    result.failed_step = step;
    result.failed_rc = (unsigned int)rc;
    cgov_write_frame(&result, sizeof(result));
    return (int)step;
}

static void run_case(unsigned int num, unsigned int i, struct CaseRecord *rec)
{
    s32 rc;
    unsigned long long id_reg = high_words[i] | flag_id;
    result_word = RESULT_FILL;
    if (num == SYS_EVENT_FLAG_WAIT)
        rc = syscall5_s32(num, id_reg, 1, MODE_AND,
                          (unsigned long)&result_word, TIMEOUT_US);
    else
        rc = syscall4_s32(num, id_reg, 1, MODE_AND,
                          (unsigned long)&result_word);
    rec->rc = (unsigned int)rc;
    rec->zero = 0;
    rec->result = result_word;
}

int main(void)
{
    s32 ret;
    unsigned int i;

    memset(&result, 0, sizeof(result));

    ret = syscall3_s32(SYS_EVENT_FLAG_CREATE,
        (unsigned long)&flag_id, (unsigned long)&flag_attr, 1);
    if (ret != 0)
        return fail(1, ret);

    for (i = 0; i < CASES; i++)
        run_case(SYS_EVENT_FLAG_WAIT, i, &result.records[i]);
    for (i = 0; i < CASES; i++)
        run_case(SYS_EVENT_FLAG_TRYWAIT, i, &result.records[CASES + i]);

    ret = syscall1_s32(SYS_EVENT_FLAG_DESTROY, flag_id);
    if (ret != 0)
        return fail(3, ret);

    cgov_write_frame(&result, sizeof(result));
    return 0;
}
