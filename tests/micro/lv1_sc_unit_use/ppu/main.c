/* PPU probe: the MSR[FP] and MSR[VXU] bits in the SRR1 that lv1 returns
 * in r12 for a user-mode `sc 1`, after the thread uses the floating-point
 * or vector unit.
 *
 * A game's PPU thread runs in problem state. lv1 refuses
 * get_logical_partition_id (74) from problem state and returns through
 * `hrfid`, with SRR0 in r11 and SRR1 in r12. SRR1 holds the thread's MSR
 * at the `sc`, so r12 shows which of the two units the MSR enables.
 *
 * The probe sends only number 74, the call the lv1_sc_return_registers
 * probe already sends. Unit use accumulates on a thread, so the cases run
 * in this order, each one `sc 1` with number 74:
 *   0 SC     nothing first: the control;
 *   1 FP     one `fadd` first;
 *   2 SC     nothing first, straight after case 1;
 *   3 FP_VX  one `fadd` and one `vaddubm` first;
 *   4 SC     nothing first, straight after case 3;
 *   5 SLEEP  `sys_timer_usleep` (141) for 1000 us first;
 *   6 FP     one `fadd` first, after the sleep.
 *
 * The unit instructions are emitted as words, so the build needs no
 * floating-point or vector compiler flag, and no other code of the probe
 * uses either unit.
 *
 * Payload, big-endian u64 words:
 *   0      NCASES
 *   8      per case, 32 bytes each: the case kind, then r3, r11 and r12
 *          as the call returned them
 */

#include <sys/process.h>
#include <sys/tty.h>

#include "cgov_out.h"
#include "cgov_lv2.h"

SYS_PROCESS_PARAM(1001, 0x10000)

#define W_SC1     0x44000022 /* sc with LEV = 1 */
#define W_FADD    0xFC21082A /* fadd f1,f1,f1 */
#define W_VADDUBM 0x10210800 /* vaddubm v1,v1,v1 */

#define STR_(x) #x
#define STR(x) STR_(x)

#define NUM_LPAR_ID 74
#define SYS_TIMER_USLEEP 141

enum { K_SC = 0, K_FP = 1, K_FP_VX = 2, K_SLEEP = 3 };

static void use_fp(void)
{
    __asm__ volatile (".long " STR(W_FADD) "\n" ::: "fr1", "memory");
}

static void use_vx(void)
{
    __asm__ volatile (".long " STR(W_VADDUBM) "\n" ::: "v1", "memory");
}

/* One `sc 1` with number 74; returns r3, r11 and r12. */
static void sc1(u64 rec[3])
{
    register u64 r3 __asm__("3") = 0;
    register u64 r11 __asm__("11") = NUM_LPAR_ID;
    register u64 r12 __asm__("12") = 0;
    __asm__ volatile (
        ".long " STR(W_SC1) "\n"
        : "+r"(r3), "+r"(r11), "+r"(r12)
        :
        : "r0", "r4", "r5", "r6", "r7", "r8", "r9", "r10", "lr", "ctr",
          "xer", "cr0", "cr1", "cr2", "cr3", "cr4", "cr5", "cr6", "cr7",
          "memory"
    );
    rec[0] = r3;
    rec[1] = r11;
    rec[2] = r12;
}

static const unsigned CASES[] = {
    K_SC, K_FP, K_SC, K_FP_VX, K_SC, K_SLEEP, K_FP,
};
#define NCASES (sizeof(CASES) / sizeof(CASES[0]))

#define OFF_CASES 8
#define CASE_SIZE 32
#define PAYLOAD   (OFF_CASES + NCASES * CASE_SIZE)

static volatile unsigned char out[PAYLOAD] __attribute__((aligned(128)));

static const char CGOV_MAGIC[4] = { 'C', 'G', 'O', 'V' };

static void put64(unsigned off, u64 v)
{
    unsigned i;
    for (i = 0; i < 8; i++)
        out[off + i] = (unsigned char)(v >> (56 - 8 * i));
}

static void write_frame(void)
{
    unsigned int written;
    unsigned int len = PAYLOAD;
    unsigned char len_be[4];
    len_be[0] = (len >> 24) & 0xFF;
    len_be[1] = (len >> 16) & 0xFF;
    len_be[2] = (len >>  8) & 0xFF;
    len_be[3] = (len      ) & 0xFF;
    sysTtyWrite(0, CGOV_MAGIC, 4, &written);
    sysTtyWrite(0, len_be, 4, &written);
    sysTtyWrite(0, (const void *)out, len, &written);
    CGOV_OUT_FILE_WRITE((const void *)out, len);
}

int main(void)
{
    u64 rec[NCASES][3];
    unsigned i, r;

    for (i = 0; i < NCASES; i++) {
        switch (CASES[i]) {
        case K_FP:
            use_fp();
            break;
        case K_FP_VX:
            use_fp();
            use_vx();
            break;
        case K_SLEEP:
            syscall1_s32(SYS_TIMER_USLEEP, 1000);
            break;
        default:
            break;
        }
        sc1(rec[i]);
    }

    for (i = 0; i < PAYLOAD; i++)
        out[i] = 0;
    put64(0, NCASES);
    for (i = 0; i < NCASES; i++) {
        unsigned base = OFF_CASES + i * CASE_SIZE;
        put64(base, CASES[i]);
        for (r = 0; r < 3; r++)
            put64(base + 8 + r * 8, rec[i][r]);
    }

    write_frame();
    return 0;
}
