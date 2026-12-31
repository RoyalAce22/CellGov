/* PPU probe: when sys_fs_write to the hard disk reads the caller's
 * buffer.
 *
 * A second PPU thread stores the low word of the time base into STAMPS
 * words of the buffer, one after the other, again and again. The main
 * thread writes the buffer to a new file while that thread runs. The
 * word that the file then holds is the last stamp before the read of
 * its place, so it gives the time of that read to within one pass of
 * the stamping thread.
 *
 * The file is /dev_hdd0/tmp/cgov_lv2_fs_write_buffer_reads.dat, made
 * with sc 801 and the mode 0600. Each case makes the file new, and
 * unlinks it at its end.
 *
 * Per case: start the stamping thread, wait for its second pass, take
 * the time, write, take the time, close, take the time, wait
 * AFTER_TICKS, stop and join the thread, open the file again, read it
 * into a second buffer, close it and unlink it. The thread stops by
 * itself after STAMP_TICKS. A progress frame goes out before each case.
 *
 * Cases: 0 a write of 1 MiB, 1 a write of 4 MiB, 2 a write of 64 KiB.
 *
 * Payload (big-endian u32): word 0 is the failed step (case << 8 |
 * step, 0 = none; 0x8000 | case in a progress frame), word 1 its return
 * code, word 2 CASE_COUNT, word 3 STAMPS. Then for each case:
 *    +0  the bytes of the write      +1  the write's return code
 *    +2  the bytes that it wrote     +3  close's return code
 *    +4  the time of the write call  +5  the time of its return
 *    +6  the time of close's return  +7  the stamping passes
 *    +8  the longest pass, in ticks  +9  the read's return code
 *   +10  the bytes that it read      +11 unlink's return code
 *   +12  the last stamp's time       +13 to +15 zero
 *   +16  the STAMPS words that the file holds, one for each
 *        1/STAMPS of the write
 * Each time is the low word of the time base.
 */

#include <string.h>

#include <sys/process.h>
#include <sys/tty.h>

#include "cgov_lv2.h"
#include "cgov_out.h"
#include "cgov_ppu.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define O_RDONLY 0x0
#define O_WRONLY 0x1
#define O_CREAT  0x40
#define O_TRUNC  0x200
#define MODE_FILE 0x180

#define CASE_COUNT 3
#define STAMPS 1024
#define HEAD 4
#define CASE_HEAD 16
#define CASE_WORDS (CASE_HEAD + STAMPS)
#define WORDS (HEAD + CASE_COUNT * CASE_WORDS)
#define PROGRESS 0x8000u

#define BUFFER_BYTES (4 * 1024 * 1024)
/* About 10 s and about 2 ms of the time base. */
#define STAMP_TICKS 798000000ull
#define AFTER_TICKS 160000ull
#define THREAD_JOINABLE 1
#define STACK_SIZE 0x4000
#define THREAD_PRIO 1001

#define EA(p) ((u64)(unsigned long)(const void *)(p))

static const char PATH[] = "/dev_hdd0/tmp/cgov_lv2_fs_write_buffer_reads.dat";
static const unsigned int SIZES[CASE_COUNT] = { 0x100000, 0x400000, 0x10000 };

static unsigned int result[WORDS] __attribute__((aligned(128)));
static volatile unsigned char buffer[BUFFER_BYTES] __attribute__((aligned(65536)));
static volatile unsigned char back[BUFFER_BYTES] __attribute__((aligned(65536)));
static volatile int fd_word __attribute__((aligned(8)));
static volatile unsigned long long count_word __attribute__((aligned(8)));

static volatile unsigned int stop;
static volatile unsigned int passes;
static volatile unsigned int longest;
static volatile unsigned int last_stamp;
static struct cg_thread_param param __attribute__((aligned(8)));

static void stamper(u64 stride)
{
    u64 start = timebase();
    u64 pass = start;
    while (!stop && pass - start < STAMP_TICKS) {
        unsigned int i;
        u64 end;
        for (i = 0; i < STAMPS; i++)
            *(volatile unsigned int *)(buffer + i * stride) = (unsigned int)timebase();
        end = timebase();
        if ((unsigned int)(end - pass) > longest)
            longest = (unsigned int)(end - pass);
        last_stamp = (unsigned int)end;
        pass = end;
        passes++;
        __sync_synchronize();
    }
    syscall1_noreturn(SYS_PPU_THREAD_EXIT, 0);
    for (;;) { }
}

static int __attribute__((noinline)) fail(unsigned int step, long long rc)
{
    result[0] = step;
    result[1] = (unsigned int)rc;
    cgov_write_frame(result, sizeof(result));
    return (int)step;
}

int main(void)
{
    unsigned int k, i;

    memset(result, 0, sizeof(result));
    result[2] = CASE_COUNT;
    result[3] = STAMPS;

    for (k = 0; k < CASE_COUNT; k++) {
        unsigned int *out = result + HEAD + k * CASE_WORDS;
        unsigned int size = SIZES[k];
        unsigned int stride = size / STAMPS;
        unsigned long long tid = 0, joined = 0;
        long long rc;
        u64 closed;

        result[0] = PROGRESS | k;
        cgov_write_frame(result, sizeof(result));
        result[0] = 0;

        memset((void *)buffer, 0, size);
        memset((void *)back, 0xEE, size);
        stop = 0;
        passes = 0;
        longest = 0;
        fd_word = -1;
        rc = cgov_sc(SYS_FS_OPEN, EA(PATH), O_WRONLY | O_CREAT | O_TRUNC, EA(&fd_word),
                     MODE_FILE, 0, 0, 0, 0);
        if (rc != 0)
            return fail(k << 8 | 1, rc);

        rc = cgov_ppu_thread_create(&tid, make_thread_param(&param, (const void *)stamper),
                                    stride, 0, THREAD_PRIO, STACK_SIZE, THREAD_JOINABLE, 0);
        if (rc != 0) {
            (void)cgov_sc(SYS_FS_CLOSE, (u64)fd_word, 0, 0, 0, 0, 0, 0, 0);
            (void)cgov_sc(SYS_FS_UNLINK, EA(PATH), 0, 0, 0, 0, 0, 0, 0);
            return fail(k << 8 | 2, rc);
        }
        closed = timebase();
        while (passes < 2 && timebase() - closed < STAMP_TICKS) { }

        count_word = 0;
        out[0] = size;
        out[4] = (unsigned int)timebase();
        rc = cgov_sc(SYS_FS_WRITE, (u64)fd_word, EA(buffer), size, EA(&count_word), 0, 0, 0, 0);
        out[5] = (unsigned int)timebase();
        out[1] = (unsigned int)rc;
        out[2] = (unsigned int)count_word;
        out[3] = (unsigned int)cgov_sc(SYS_FS_CLOSE, (u64)fd_word, 0, 0, 0, 0, 0, 0, 0);
        closed = timebase();
        out[6] = (unsigned int)closed;
        while (timebase() - closed < AFTER_TICKS) { }
        stop = 1;
        __sync_synchronize();
        rc = syscall2_s32(SYS_PPU_THREAD_JOIN, tid, EA(&joined));
        out[7] = passes;
        out[8] = longest;
        out[12] = last_stamp;

        count_word = 0;
        out[9] = (unsigned int)cgov_sc(SYS_FS_OPEN, EA(PATH), O_RDONLY, EA(&fd_word), 0,
                                       0, 0, 0, 0);
        if (out[9] == 0) {
            out[9] = (unsigned int)cgov_sc(SYS_FS_READ, (u64)fd_word, EA(back), size,
                                           EA(&count_word), 0, 0, 0, 0);
            (void)cgov_sc(SYS_FS_CLOSE, (u64)fd_word, 0, 0, 0, 0, 0, 0, 0);
        }
        out[10] = (unsigned int)count_word;
        out[11] = (unsigned int)cgov_sc(SYS_FS_UNLINK, EA(PATH), 0, 0, 0, 0, 0, 0, 0);
        for (i = 0; i < STAMPS; i++)
            out[CASE_HEAD + i] = *(volatile unsigned int *)(back + i * stride);
        if (rc != 0)
            return fail(k << 8 | 3, rc);
    }

    cgov_write_frame(result, sizeof(result));
    return 0;
}
