/* PPU program: the SRR1 that the running kernel saved at its external and
 * decrementer vectors, read back from the kernel's two interrupt stack
 * frames through the CFW's lv2 peek (syscall 6).
 *
 * The stock 4.93 kernel's external entry at 0x800000000007db8c takes the
 * stack top at +0x18 of the hardware thread's record, builds a 320-byte
 * frame below it, and stores SRR0 at +0x18 and SRR1 at +0x20 of the
 * frame. The decrementer entry at 0x800000000007e698 does the same. The
 * system call entry at 0x8000000000275a90 uses the thread's own stack, so
 * a peek leaves the frame as the last interrupt wrote it.
 *
 * After an interrupt that switches threads, the kernel pops the frame and
 * calls functions on the same stack. A callee of its 112-byte frame can
 * store that frame's address, stack top - 112, over the saved SRR1. The
 * probe counts such a sample apart and does not sort it.
 *
 * The probe spins in user mode, then reads SRR0 and SRR1 of both frames
 * twice, and repeats. It keeps a sample when the two reads agree. It
 * sorts each sample by where SRR0 points, and counts each SRR1 value.
 *
 * The frame addresses are constants. The probe reads the TOC word, the
 * slot of the record array and the stack pointer at +0x20 of each record
 * first, and reads the frames only when each holds its stock value. It
 * reads no kernel code, calls nothing in the kernel and writes no kernel
 * memory.
 *
 * Result layout (1280 bytes, big-endian u64):
 *   word 0  the TOC word
 *   word 1  the slot of the record array
 *   word 2  +0x20 of record 0        word 3  +0x20 of record 1
 *   word 4  1 when words 0 to 3 are stock
 *   word 5  the passes of the loop
 *   word 6  the first address of the spin loop
 *   word 7  the address after the spin loop
 *   word 8  samples dropped because the two reads differ
 *   word 9  samples dropped because their table was full
 *   word 10 samples dropped because the kernel reused the SRR1 word
 *   words 11 to 15 zero
 *   word 16 on: for each record, for each class (0 the spin loop, 1 other
 *   user code, 2 the kernel), 8 entries of three words: the SRR1 value,
 *   the samples that hold it, and SRR0 of the first of them. An entry
 *   with 0 samples is unused.
 */

#include <string.h>

#include <ppu-types.h>
#include <sys/process.h>
#include <sys/tty.h>

#include "cgov_lv2.h"
#include "cgov_out.h"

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
/* The frame that the kernel's thread switch builds at the stack top. */
#define SWITCH_FRAME  112ULL

/* The CFW's lv2 peek: r3 = address in, the 64-bit word there out. */
#define CFW_LV2_PEEK 6

#define PASSES      8000
#define SPIN_TICKS  20000ULL /* about 250 us at 79.8 MHz */

#define HEADER_WORDS 16
#define CLASSES      3
#define ENTRIES      8
#define ENTRY_WORDS  3
#define WORDS (HEADER_WORDS + RECORD_COUNT * CLASSES * ENTRIES * ENTRY_WORDS)

static const u64 stack_top[RECORD_COUNT] = {
    0x800000000036a500ULL,
    0x800000000036b500ULL,
};

static volatile u64 result[WORDS] __attribute__((aligned(128)));

static u64 peek(u64 addr)
{
    return (u64)cgov_sc(CFW_LV2_PEEK, addr, 0, 0, 0, 0, 0, 0, 0);
}

/* Spins for `ticks` time base ticks. Gives the first address of the loop
 * and the address after it. */
static void __attribute__((noinline)) spin(u64 ticks, u64 *first, u64 *end)
{
    u64 start, now, at, after;

    __asm__ volatile (
        "bl 1f\n"
        "1: mflr %2\n"
        "addi %3, %2, 3f - 1b\n"
        "addi %2, %2, 2f - 1b\n"
        "mftb %0\n"
        "2: mftb %1\n"
        "subf %1, %0, %1\n"
        "cmpld 7, %1, %4\n"
        "blt 7, 2b\n"
        "3:\n"
        : "=&r"(start), "=&r"(now), "=&b"(at), "=&b"(after)
        : "r"(ticks)
        : "lr", "cr7");
    *first = at;
    *end = after;
}

static void count(unsigned int record, unsigned int class, u64 srr0, u64 srr1)
{
    volatile u64 *entry = &result[HEADER_WORDS
        + (record * CLASSES + class) * ENTRIES * ENTRY_WORDS];
    unsigned int n;

    for (n = 0; n < ENTRIES; n++, entry += ENTRY_WORDS) {
        if (entry[1] == 0) {
            entry[0] = srr1;
            entry[2] = srr0;
        }
        if (entry[0] == srr1) {
            entry[1]++;
            return;
        }
    }
    result[9]++;
}

int main(void)
{
    unsigned int pass;
    unsigned int record;
    unsigned int class;
    u64 first = 0;
    u64 end = 0;
    u64 frame, srr0, srr1;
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
        for (pass = 0; pass < PASSES; pass++) {
            spin(SPIN_TICKS, &first, &end);
            for (record = 0; record < RECORD_COUNT; record++) {
                frame = stack_top[record] - FRAME_SIZE;
                srr0 = peek(frame + FRAME_SRR0);
                srr1 = peek(frame + FRAME_SRR1);
                if (peek(frame + FRAME_SRR0) != srr0
                    || peek(frame + FRAME_SRR1) != srr1) {
                    result[8]++;
                    continue;
                }
                if (srr1 == stack_top[record] - SWITCH_FRAME) {
                    result[10]++;
                    continue;
                }
                if (srr0 >> 63)
                    class = 2;
                else if (srr0 >= first && srr0 < end)
                    class = 0;
                else
                    class = 1;
                count(record, class, srr0, srr1);
            }
        }
        result[5] = pass;
        result[6] = first;
        result[7] = end;
    }

    cgov_write_frame(result, sizeof(result));
    return 0;
}
