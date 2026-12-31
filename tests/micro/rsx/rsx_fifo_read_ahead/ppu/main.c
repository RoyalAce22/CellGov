/* PPU program: shows how far the RSX moves GET ahead of the commands that
 * it runs. It brings up an RSX context through libgcm and writes 1536
 * plain commands by hand behind libgcm's own. Each run stores PUT once
 * and then reads GET over and over, with the time base of each read.
 *
 * The kinds of command:
 *   0  NO_OPERATION of the 3D class with one argument, 0
 *   1  a reference write of 0
 *   2  a non-increment NO_OPERATION with 8 arguments, 0 (192 of them)
 *   3  the word 0, a method header with no argument
 * Each run ends with a reference write, which the program waits for.
 *
 * No run waits on a semaphore, and none selects a semaphore object.
 *
 * Payload (big-endian u32 words):
 *   0  rsxInit rc
 *   1  the runs that ended
 *   2  the runs that timed out; the first one ends the program
 *   3  the time base frequency in Hz
 *   4 + 2 * (64 * (4 * kind + run) + sample), two words:
 *      the time base ticks from just before the store of PUT to the end of
 *      the read; the words that GET is past its start
 *   2052 + 2 * (4 * kind + run), two words:
 *      the ticks at which a read showed the reference word; the words of
 *      the run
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

#define NON_INCREMENT 0x40000000u
#define COUNT_SHIFT   18

#define SET_REFERENCE 0x0050
#define NO_OPERATION  0x0100

#define KINDS   4
#define RUNS    4
#define SAMPLES 64
#define METHODS 1536
#define HEAD    4
#define TAIL    (HEAD + 2 * SAMPLES * KINDS * RUNS)
#define WORDS   (TAIL + 2 * KINDS * RUNS)

static unsigned int result[WORDS] __attribute__((aligned(128)));
static gcmContextData *context;
static gcmControlRegister *control;
static volatile u32 *next;
static u32 next_offset;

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

static void commands(unsigned int kind)
{
    unsigned int i, k;
    for (i = 0; i < METHODS; i++) {
        switch (kind) {
        case 0:
            emit((1u << COUNT_SHIFT) | NO_OPERATION);
            emit(0);
            break;
        case 1:
            emit((1u << COUNT_SHIFT) | SET_REFERENCE);
            emit(0);
            break;
        case 2:
            emit(NON_INCREMENT | (8u << COUNT_SHIFT) | NO_OPERATION);
            for (k = 0; k < 8; k++)
                emit(0);
            i += 7;
            break;
        default:
            emit(0);
            break;
        }
    }
}

/* Runs one case. Nonzero when it timed out. */
static int run(unsigned int kind, unsigned int at, u32 mark)
{
    unsigned int *out = &result[HEAD + 2 * SAMPLES * at];
    u32 start = next_offset;
    unsigned int i;
    unsigned long long from;

    commands(kind);
    emit((1u << COUNT_SHIFT) | SET_REFERENCE);
    emit(mark);
    result[TAIL + 2 * at + 1] = (next_offset - start) / 4;

    __asm__ volatile("sync" : : : "memory");
    from = ticks();
    control->put = next_offset;
    for (i = 0; i < SAMPLES; i++) {
        u32 get = control->get;
        __asm__ volatile("eieio" : : : "memory");
        out[2 * i] = (unsigned int)(ticks() - from);
        out[2 * i + 1] = (get - start) / 4;
    }
    for (i = 0; i < MAX_POLLS; i++) {
        if (control->ref == mark) {
            result[TAIL + 2 * at] = (unsigned int)(ticks() - from);
            return 0;
        }
    }
    return 1;
}

int main(void)
{
    sys_mem_addr_t host = 0;
    unsigned int kind, turn;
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
    next = (volatile u32 *)context->current;
    rsxAddressToOffset((void *)next, &next_offset);
    result[3] = (unsigned int)sysGetTimebaseFrequency();

    /* Libgcm's own commands end first. */
    rsxFlushBuffer(context);
    for (turn = 0; turn < MAX_POLLS && control->get != next_offset; turn++)
        ;

    for (turn = 0; turn < RUNS; turn++) {
        for (kind = 0; kind < KINDS; kind++) {
            unsigned long long rest;
            if (run(kind, RUNS * kind + turn, 0x20000 + result[1])) {
                result[2]++;
                goto done;
            }
            result[1]++;
            rest = ticks() + 8000;
            while (ticks() < rest)
                ;
        }
    }

done:
    cgov_write_frame(result, sizeof(result));
    return 0;
}
