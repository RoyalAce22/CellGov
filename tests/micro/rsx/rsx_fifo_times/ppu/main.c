/* PPU program: times the RSX FIFO with the time base. It brings up an RSX
 * context through libgcm and writes plain commands by hand behind libgcm's
 * own. Each case stores PUT once, and then reads GET, the reference word
 * and a label in turn until all three show the end of the case.
 *
 * A case is N commands of one kind and then the same tail: a label
 * release, and a reference write behind it. The kinds:
 *   0  the word 0, a method header with no argument
 *   1  NO_OPERATION of the 3D class, with the argument 0
 *   2  a reference write of 0
 *   3  a jump to the next word
 *   4  a call of a subroutine that returns at once
 * N is 0, 1, 16, 256 or 1024. Each case runs 8 times.
 *
 * No case waits on a semaphore, and none selects a semaphore object.
 *
 * Payload (big-endian u32 words):
 *   0  rsxInit rc
 *   1  the cases that ended
 *   2  the cases that timed out; the first one ends the run
 *   3  time base ticks of 64 reads of GET
 *   4  time base ticks of 64 reads of the reference word
 *   5  time base ticks of 64 reads of the label
 *   6  time base ticks of 64 reads of the time base
 *   7  the time base frequency in Hz
 *   8 + 4 * (8 * (5 * kind + index of N) + run), four words:
 *      the time base ticks from just before the store of PUT until a read
 *      showed: GET past its start; GET at PUT; the reference word of the
 *      tail; the label value of the tail
 */

#include <sys/memory.h>
#include <sys/process.h>
#include <sys/systime.h>
#include <sys/tty.h>
#include <rsx/gcm_sys.h>
#include <rsx/rsx.h>

#include "cgov_out.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define HOST_SIZE (1024 * 1024)
#define CMD_SIZE  0x80000
#define MAX_POLLS 1000000u

#define JUMP   0x20000000u
#define CALL   0x00000002u
#define RETURN 0x00020000u

#define SET_REFERENCE     0x0050
#define SEMAPHORE_OFFSET  0x0064
#define SEMAPHORE_RELEASE 0x006C
#define NO_OPERATION      0x0100

#define LABEL 64
#define LABEL_STRIDE 0x10

#define KINDS 5
#define SIZES 5
#define RUNS  8
#define HEAD  8
#define WORDS (HEAD + 4 * KINDS * SIZES * RUNS)

static const unsigned int sizes[SIZES] = { 0, 1, 16, 256, 1024 };

static unsigned int result[WORDS] __attribute__((aligned(128)));
static gcmContextData *context;
static gcmControlRegister *control;
static volatile u32 *label;
/* The address and the offset of the next command word. */
static volatile u32 *next;
static u32 next_offset;
/* The offset of a RETURN. */
static u32 subroutine;

static inline unsigned long long ticks(void)
{
    unsigned long long tb;
    __asm__ volatile("mftb %0" : "=r"(tb));
    return tb;
}

static void emit(u32 word)
{
    *next++ = word;
    next_offset += 4;
}

static void method(u32 number, u32 argument)
{
    emit((1u << 18) | number);
    emit(argument);
}

static void command(unsigned int kind)
{
    switch (kind) {
    case 0: emit(0); break;
    case 1: method(NO_OPERATION, 0); break;
    case 2: method(SET_REFERENCE, 0); break;
    case 3: emit(JUMP | (next_offset + 4)); break;
    default: emit(subroutine | CALL); break;
    }
}

static unsigned int read_cost(volatile u32 *word)
{
    unsigned int i;
    unsigned long long start = ticks();
    for (i = 0; i < 64; i++) {
        (void)*word;
        __asm__ volatile("eieio" : : : "memory");
    }
    return (unsigned int)(ticks() - start);
}

/* Runs one case. Nonzero when it timed out. */
static int run(unsigned int kind, unsigned int size, u32 mark, unsigned int *out)
{
    u32 start = next_offset;
    u32 put;
    unsigned int i, seen = 0;
    unsigned long long from;

    for (i = 0; i < size; i++)
        command(kind);
    method(SEMAPHORE_OFFSET, LABEL * LABEL_STRIDE);
    method(SEMAPHORE_RELEASE, mark);
    method(SET_REFERENCE, mark);
    put = next_offset;

    __asm__ volatile("sync" : : : "memory");
    from = ticks();
    control->put = put;
    for (i = 0; i < MAX_POLLS && seen != 15; i++) {
        u32 get = control->get;
        if (!(seen & 1) && get != start) {
            out[0] = (unsigned int)(ticks() - from);
            seen |= 1;
        }
        if (!(seen & 2) && get == put) {
            out[1] = (unsigned int)(ticks() - from);
            seen |= 2;
        }
        if (!(seen & 4) && control->ref == mark) {
            out[2] = (unsigned int)(ticks() - from);
            seen |= 4;
        }
        if (!(seen & 8) && *label == mark) {
            out[3] = (unsigned int)(ticks() - from);
            seen |= 8;
        }
    }
    return seen != 15;
}

int main(void)
{
    sys_mem_addr_t host = 0;
    unsigned int kind, size, turn;
    s32 rc;

    if (sysMemoryAllocate(HOST_SIZE, SYS_MEMORY_PAGE_SIZE_1M, &host) != 0) {
        result[0] = 0xFFFFFFFFu;
        cgov_write_frame(result, sizeof(result));
        return 1;
    }
    rc = rsxInit(&context, CMD_SIZE, HOST_SIZE, (void *)(unsigned long)host);
    result[0] = (unsigned int)rc;
    if (rc != 0) {
        cgov_write_frame(result, sizeof(result));
        return 1;
    }
    control = gcmGetControlRegister();
    label = gcmGetLabelAddress(LABEL);
    *label = 0;
    next = (volatile u32 *)context->current;
    rsxAddressToOffset((void *)next, &next_offset);

    /* The subroutine, behind a jump over it. */
    emit(JUMP | (next_offset + 8));
    subroutine = next_offset;
    emit(RETURN);

    result[3] = read_cost(&control->get);
    result[4] = read_cost(&control->ref);
    result[5] = read_cost(label);
    {
        unsigned int i;
        unsigned long long start = ticks();
        for (i = 0; i < 64; i++)
            (void)ticks();
        result[6] = (unsigned int)(ticks() - start);
    }
    result[7] = (unsigned int)sysGetTimebaseFrequency();

    for (turn = 0; turn < RUNS; turn++) {
        for (kind = 0; kind < KINDS; kind++) {
            for (size = 0; size < SIZES; size++) {
                unsigned int at = RUNS * (SIZES * kind + size) + turn;
                unsigned long long rest = ticks() + 2000;
                if (run(kind, sizes[size], 0x10000 + result[1], &result[HEAD + 4 * at])) {
                    result[2]++;
                    goto done;
                }
                result[1]++;
                while (ticks() < rest)
                    ;
            }
        }
    }

done:
    cgov_write_frame(result, sizeof(result));
    return 0;
}
