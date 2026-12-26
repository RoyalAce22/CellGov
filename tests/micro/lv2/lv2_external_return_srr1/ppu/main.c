/* PPU program: the SRR1 of an external interrupt that lv1 raised on the
 * return from a hypercall, read back from the running kernel's interrupt
 * stack frames through the CFW's lv2 peek (syscall 6).
 *
 * The frame does not name its vector, and an external interrupt and a
 * decrementer interrupt store the same registers in it. Two other words
 * tell them apart:
 *
 * - The frame's r11, at +0x98. When lv1's return raises an external
 *   interrupt, it gives r11 the vector, 0x500. Any other return through
 *   hrfid gives r11 the address after the `sc`.
 * - The doubleword at stack top - 416. The external entry at
 *   0x800000000007db8c calls its handler from 0x800000000007dd24, and the
 *   handler stores its return address there. The decrementer entry at
 *   0x800000000007e698 calls from 0x800000000007e78c, and its handler
 *   stores its return address at the same place. Later calls overwrite the
 *   word, so it names the entry only while the handler runs.
 *
 * The kernel's idle thread calls lv1_pause in a loop with MSR[EE] = 1. An
 * interrupt that ends the pause has the address after that `sc`,
 * 0x8000000000265188, in SRR0.
 *
 * The probe reads SRR0, SRR1, r11 and the return address of both frames
 * twice, without a pause, for RUN_TICKS. It keeps a sample when the two
 * reads agree. It counts the samples whose SRR0 is the idle address, and
 * those whose return address is the external entry's.
 *
 * The frame addresses are constants. The probe reads the TOC word, the
 * slot of the record array and the stack pointer at +0x20 of each record
 * first, and reads the frames only when each holds its stock value. It
 * reads no kernel code, calls nothing in the kernel and writes no kernel
 * memory.
 *
 * Result layout (3328 bytes, big-endian u64):
 *   word 0  the TOC word
 *   word 1  the slot of the record array
 *   word 2  +0x20 of record 0        word 3  +0x20 of record 1
 *   word 4  1 when words 0 to 3 are stock
 *   word 5  the passes of the loop
 *   word 6  samples dropped because the two reads differ
 *   word 7  samples dropped because their table was full
 *   word 8  samples dropped because the kernel reused the SRR1 word
 *   word 9  samples dropped because they are of neither kind
 *   words 10 to 15 zero
 *   word 16 on: for each record, 40 entries of five words: the class, SRR1,
 *   the samples of both, and SRR0 and r11 of the first of them. An entry
 *   with 0 samples is unused.
 *
 * The class is entry * 16 + site * 4 + r11:
 *   entry  1 the external entry, 2 the decrementer entry, 0 overwritten
 *   site   1 when SRR0 is the idle address, else 0
 *   r11    1 when r11 is 0x500, 2 when r11 is SRR0, else 0
 */

#include <string.h>

#include <ppu-types.h>
#include <sys/process.h>
#include <sys/tty.h>

#include "cgov_lv2.h"
#include "cgov_out.h"
#include "cgov_ppu.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define TOC_WORD      0x8000000000003000ULL
#define TOC           0x800000000034fbb0ULL
#define RECORDS_SLOT  0x8000000000347d38ULL
#define RECORDS       0x8000000000368f80ULL
#define RECORD_SIZE   640ULL
#define RECORD_COUNT  2
#define STACK_WORD    0x20ULL
#define FRAME_SIZE    320ULL
#define FRAME_SRR0    0x18ULL
#define FRAME_SRR1    0x20ULL
#define FRAME_R11     0x98ULL
/* The handler's return address, below the stack top. */
#define RETURN_WORD   416ULL
/* The frame that the kernel's thread switch builds at the stack top. */
#define SWITCH_FRAME  112ULL

#define EXTERNAL_RETURN    0x800000000007dd28ULL
#define DECREMENTER_RETURN 0x800000000007e790ULL
#define IDLE_SRR0          0x8000000000265188ULL
#define EXTERNAL_VECTOR    0x500ULL

/* The CFW's lv2 peek: r3 = address in, the 64-bit word there out. */
#define CFW_LV2_PEEK 6

#define RUN_TICKS 638400000ULL /* about 8 s at 79.8 MHz */

#define HEADER_WORDS 16
#define ENTRIES      40
#define ENTRY_WORDS  5
#define WORDS (HEADER_WORDS + RECORD_COUNT * ENTRIES * ENTRY_WORDS)

struct sample {
    u64 srr0;
    u64 srr1;
    u64 r11;
    u64 ret;
};

static const u64 stack_top[RECORD_COUNT] = {
    0x800000000036a500ULL,
    0x800000000036b500ULL,
};

static volatile u64 result[WORDS] __attribute__((aligned(128)));

static u64 peek(u64 addr)
{
    return (u64)cgov_sc(CFW_LV2_PEEK, addr, 0, 0, 0, 0, 0, 0, 0);
}

static void read_sample(u64 top, struct sample *s)
{
    u64 frame = top - FRAME_SIZE;

    s->ret = peek(top - RETURN_WORD);
    s->srr0 = peek(frame + FRAME_SRR0);
    s->srr1 = peek(frame + FRAME_SRR1);
    s->r11 = peek(frame + FRAME_R11);
}

static void count(unsigned int record, u64 class, const struct sample *s)
{
    volatile u64 *entry = &result[HEADER_WORDS + record * ENTRIES * ENTRY_WORDS];
    unsigned int n;

    for (n = 0; n < ENTRIES; n++, entry += ENTRY_WORDS) {
        if (entry[2] == 0) {
            entry[0] = class;
            entry[1] = s->srr1;
            entry[3] = s->srr0;
            entry[4] = s->r11;
        }
        if (entry[0] == class && entry[1] == s->srr1) {
            entry[2]++;
            return;
        }
    }
    result[7]++;
}

static void sort(unsigned int record)
{
    struct sample a, b;
    u64 entry = 0;
    u64 site, r11 = 0;

    read_sample(stack_top[record], &a);
    read_sample(stack_top[record], &b);
    if (a.srr0 != b.srr0 || a.srr1 != b.srr1 || a.r11 != b.r11 || a.ret != b.ret) {
        result[6]++;
        return;
    }
    if (a.srr1 == stack_top[record] - SWITCH_FRAME) {
        result[8]++;
        return;
    }
    if (a.ret == EXTERNAL_RETURN)
        entry = 1;
    else if (a.ret == DECREMENTER_RETURN)
        entry = 2;
    site = a.srr0 == IDLE_SRR0;
    if (a.r11 == EXTERNAL_VECTOR)
        r11 = 1;
    else if (a.r11 == a.srr0)
        r11 = 2;
    if (!site && entry != 1) {
        result[9]++;
        return;
    }
    count(record, entry * 16 + site * 4 + r11, &a);
}

int main(void)
{
    unsigned int record;
    u64 start;
    int stock = 1;

    memset((void *)result, 0, sizeof(result));

    result[0] = peek(TOC_WORD);
    result[1] = peek(RECORDS_SLOT);
    stock &= result[0] == TOC;
    stock &= result[1] == RECORDS;
    if (stock) {
        for (record = 0; record < RECORD_COUNT; record++) {
            result[2 + record] = peek(RECORDS + RECORD_SIZE * record + STACK_WORD);
            stock &= result[2 + record] == stack_top[record];
        }
    }

    if (stock) {
        result[4] = 1;
        start = timebase();
        while (timebase() - start < RUN_TICKS) {
            for (record = 0; record < RECORD_COUNT; record++)
                sort(record);
            result[5]++;
        }
    }

    cgov_write_frame(result, sizeof(result));
    return 0;
}
