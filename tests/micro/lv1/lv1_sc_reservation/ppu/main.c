/* PPU probe: whether a reservation outlives a user-mode `sc 1`.
 *
 * lv1's `sc` vector has two returns. A number past the end of its
 * hypercall table returns through `rfid`. A number in the table returns
 * through `hrfid`, also when lv1 refuses it from problem state.
 *
 * The reserved line is the 128-byte-aligned start of a buffer. Each
 * trial: lwarx on the line, then the case's call, then stwcx. on the
 * line, recording CR0[EQ]. TRIALS trials per case.
 *   0  control: no call
 *   1  256: past the end of the table
 *   2  14: an entry of the live 4.93 table that holds the invalid-call
 *      function
 *   3  74: get_logical_partition_id, which lv1 refuses from problem state
 * The lv1_sc_return_registers probe sends the same numbers, and no answer
 * to one of them changes state.
 *
 * Payload (big-endian u32 words):
 *   0  TRIALS
 *   1 + 4c, case c: the hypercall number (0 in case 0), the trials whose
 *           stwcx. stored, the trials whose r3 equals the last trial's,
 *           the low word of the last trial's r3
 */

#include <string.h>

#include <sys/process.h>
#include <sys/tty.h>

#include "cgov_out.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define W_SC1 0x44000022 /* sc with LEV = 1 */

#define STR_(x) #x
#define STR(x) STR_(x)

#define CASES 4
#define CASE_WORDS 4
#define WORDS (1 + CASE_WORDS * CASES)
#define TRIALS 32

static volatile unsigned int result[WORDS] __attribute__((aligned(128)));
static volatile unsigned int buf[32] __attribute__((aligned(128)));

static const u64 NUMBERS[CASES] = { 0, 256, 14, 74 };

/* One trial with `CALL` between the lwarx and the stwcx. */
#define TRIAL(CALL) \
    __asm__ volatile ( \
        "lwarx 5,0,%[line]\n" \
        CALL \
        "stwcx. %[value],0,%[line]\n" \
        "mfcr %[cr]\n" \
        : "+r"(r3), "+r"(r11), [cr] "=&r"(cr) \
        : [line] "r"(&buf[0]), [value] "r"(value) \
        : "r0", "r4", "r5", "r6", "r7", "r8", "r9", "r10", "r12", \
          "lr", "ctr", "xer", "cr0", "cr1", "cr2", "cr3", "cr4", "cr5", \
          "cr6", "cr7", "memory" \
    )

/* Runs one trial and returns CR0[EQ]. `*r3_out` gets r3. */
static unsigned int __attribute__((noinline)) trial(unsigned int c, unsigned int value,
                                                    u64 *r3_out)
{
    register u64 r3 __asm__("3") = 0;
    register u64 r11 __asm__("11") = NUMBERS[c];
    unsigned int cr;
    if (c == 0)
        TRIAL("");
    else
        TRIAL(".long " STR(W_SC1) "\n");
    *r3_out = r3;
    return (cr >> 29) & 1;
}

int main(void)
{
    static u64 r3s[TRIALS];
    unsigned int c, i;

    memset((void *)result, 0, sizeof(result));
    result[0] = TRIALS;
    for (c = 0; c < CASES; c++) {
        volatile unsigned int *w = &result[1 + CASE_WORDS * c];
        w[0] = (unsigned int)NUMBERS[c];
        for (i = 0; i < TRIALS; i++)
            w[1] += trial(c, 0x5A5A0000u + i, &r3s[i]);
        for (i = 0; i < TRIALS; i++)
            w[2] += r3s[i] == r3s[TRIALS - 1];
        w[3] = (unsigned int)r3s[TRIALS - 1];
    }

    cgov_write_frame(result, sizeof(result));
    return 0;
}
