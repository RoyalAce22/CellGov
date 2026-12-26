/* PPU probe: r28..r31 and r0 at the interrupt of an lmw, lswi or lswx
 * that faults part way.
 *
 * Each case runs one load in a child thread. In most cases the form is
 * invalid: RA, or RB of an lswx, lies in the range of registers that the
 * load writes. In the page cases the load leaves mapped memory, and in
 * the RSX cases it runs into RSX local memory. The probe reads the
 * child's registers after the interrupt and before the kernel removes the
 * child:
 *
 *   1. Main gives the id of its event queue to system call 944. From
 *      then on, a thread of this process that takes a fatal interrupt
 *      stops, and the kernel sends an event to the queue. No other
 *      thread stops.
 *   2. The child sets r28..r31, r9 and XER from its case and runs the
 *      load.
 *   3. Main receives the event and reads the stopped child's PC,
 *      r28..r31 and r0 with system call 906.
 *   4. Main ends the arrangement with 945 and continues the stopped
 *      child with 903. The child takes the same interrupt again, and the
 *      kernel removes it, as it does in the ppu_exception_seen probes.
 *
 * One case ends before the next begins, so at most one child is stopped
 * at a time. The kernel can refuse 945 to a process that it lets send
 * 944, and the stopped child would then stay. Main therefore sends 945
 * once before the first 944, and runs no case unless the answer is
 * NOT_ARRANGED, which shows that the kernel accepts the call.
 *
 * Every wait is a bounded poll. Main writes a progress record before
 * each step, so a run that ends at a step leaves that record and each
 * case before it. The run ends at the first case whose set-up or
 * tear-down fails, or whose child sends no event. A build with
 * CASE_LIMIT set runs only the first CASE_LIMIT cases.
 *
 * The words are emitted with .long because the assembler refuses the
 * invalid forms. A label marks each of them, so main can compare the PC
 * that 906 returned with the address of the case's load.
 *
 * No load uses an address that a system call returned. Each one is at an
 * address the link gives, or just below SEAM. A returned PC is only compared
 * and recorded.
 *
 * A register that the case does not name holds PRESET(n) before the load.
 * The window holds the bytes 0x10, 0x11, ... The page cases load across
 * the end of the 64 KiB page that holds the program's TOC, and the load
 * takes a data storage interrupt at the next page, which holds nothing.
 * Some of them run a valid form. Main asks system call 351 about both
 * pages first, and skips the page cases unless the first is mapped and
 * the second is not. The first page is in the program's writable segment,
 * and main stores EDGE_WORDS in its last four words.
 *
 * Main sets up the RSX ahead of the first RSX case. libgcm brings up an
 * RSX context, which maps caching-inhibited local memory at SEAM, and
 * main maps a cacheable 1 MiB segment that ends at SEAM. Each load starts
 * in the last four words of that segment, which hold SEAM_WORDS. The
 * ppu_may_trap_rsx_straddle probes use the same map. Main skips the RSX
 * cases if a step of the set-up fails.
 *
 * Payload (big-endian u32 words):
 *   0   DONE ("KEPT") once main finished, PROGRESS ("PROG") in a
 *       progress record
 *   1   the step a progress record names (0 otherwise): the case times
 *       16 plus 1 the 944, 2 the create, 3 the wait for the event, 4 the
 *       register reads, 5 the 945, 6 the continue; 0x1000 the set-up;
 *       0x1001 the first 945; 0x1002 the RSX set-up
 *   2   the return code of 351 on the TOC's page
 *   3   the queue create's return code
 *   4   the return code of the last 944, SKIP when none was sent
 *   5   the return code of the last case's 945, SKIP when none was sent
 *   6   the queue destroy's return code
 *   7   the return code of 351 on the next page
 *   8   zero
 *   9   the return code of the 945 sent before the first 944
 *   10..11  zero
 *   12 the RSX set-up: 0 when it is ready, else the step that failed: 1
 *       the allocation, 2 rsxInit, 3 a reserve (330), 4 no area at
 *       SEAM_AREA, 5 the segment (332), 6 the map (334); SKIP when it was
 *       not reached
 *   13  the return code of the set-up's last call
 *   14  zero
 *   15  the first nonzero return code of the RSX tear-down, or 0
 *   16..19  the last four words of the TOC's page, SKIP when the page
 *       cases are skipped
 *   20..23  the last four words of the segment that ends at SEAM, SKIP
 *       when the RSX cases are skipped
 *   24 + 26 * c, the record of case c:
 *     +0      the child's create and start return code, SKIP for a case
 *             that did not run
 *     +1      1 once the event arrived, 0 if none did
 *     +2..3   the event's source, high and low word
 *     +4..5   the event's first data doubleword
 *     +6      1 if the second data doubleword is the child's thread id
 *     +7..8   the event's third data doubleword
 *     +9      1 if the stopped child's PC is the address of the case's
 *             load, or else the low 32 bits of the PC
 *     +10     the first nonzero return code of the six 906 calls, or 0
 *     +11..18 r28, r29, r30 and r31, high and low word each
 *     +19     the access address, low 32 bits
 *     +20     1 if the child passed the instruction
 *     +21     the return code of 903, SKIP if it was not sent
 *     +22     the per-thread answer of 903
 *     +23     system call 48 (get priority) on the child at the end: 0
 *             while the thread exists
 *     +24..25 r0, high and low word
 */

#include <string.h>

#include <sys/memory.h>
#include <sys/process.h>
#include <sys/tty.h>
#include <rsx/gcm_sys.h>
#include <rsx/rsx.h>

#include "cgov_out.h"
#include "cgov_lv2.h"
#include "cgov_ppu.h"

SYS_PROCESS_PARAM(1001, 0x10000)

/* sys_dbg_continue_threads(entries*, count)
 * [OFW-4.93 lv2_kernel a:0x8000000000365818] */
#define DBG_CONTINUE_THREADS 903
/* sys_dbg_read_thread_register(thread*, selector*, out*)
 * [OFW-4.93 lv2_kernel a:0x8000000000365830] */
#define DBG_READ_THREAD_REGISTER 906
/* sys_dbg_initialize_ppu_exception_handler(queue id)
 * [OFW-4.93 lv2_kernel a:0x8000000000365960] */
#define DBG_INITIALIZE_PPU_EXCEPTION_HANDLER 944
/* sys_dbg_finalize_ppu_exception_handler(queue id)
 * [OFW-4.93 lv2_kernel a:0x8000000000365968] */
#define DBG_FINALIZE_PPU_EXCEPTION_HANDLER 945

/* The register classes of 906. */
#define CLASS_GPR 3
#define CLASS_PC  9
/* 906 on a thread that has not stopped yet. */
#define NOT_STOPPED 0x8001040Du
/* 945 in a process with no arrangement
 * [OFW-4.93 lv2_kernel a:0x800000000008e938-0x800000000008e950]. */
#define NOT_ARRANGED 0x8001042Bu

#define CASE_COUNT 144
#ifndef CASE_LIMIT
#define CASE_LIMIT CASE_COUNT
#endif
#define HEADER_WORDS 24
#define EDGE_AT 16
#define SEAM_AT 20
#define CASE_WORDS 26
#define WORDS (HEADER_WORDS + CASE_WORDS * CASE_COUNT)

#define DONE     0x4B455054u /* "KEPT" */
#define PROGRESS 0x50524F47u /* "PROG" */
#define SKIP     0x5C1F5C1Fu
#define STEP_SETUP     0x1000
#define STEP_FIRST_945 0x1001
#define STEP_RSX       0x1002

#define THREAD_JOINABLE 1
#define CHILD_PRIO 1000
#define STACK_SIZE 0x4000
#define PAGE_SIZE 0x10000ul
#define TOC_BIAS  0x8000ul
#define EVENT_POLLS 400   /* times POLL_US: two seconds */
#define STOP_POLLS  200   /* times POLL_US: one second */
#define DRAIN_LIMIT 4     /* the kernel sends one event as 945 runs */
#define POLL_US     5000
#define SETTLE_US   50000

#define EA(p) ((u64)(unsigned long)(p))

/* What a register holds before the load. */
#define PRESET(n) (0xA0A1A2A3B0B1B200ull | (n))
/* Stands for the access address in a case's registers. */
#define AT 0xFFFFFFFFFFFFFFFFull
/* The last words of the page that the page cases run off, and the last
 * words ahead of SEAM. */
#define TAIL_WORDS 4
static const unsigned int EDGE_WORDS[TAIL_WORDS] = {
    0x31323334u, 0xD1D2D3D4u, 0xE1E2E3E4u, 0xC1C2C3C4u
};
static const unsigned int SEAM_WORDS[TAIL_WORDS] = {
    0x41424344u, 0x51525354u, 0x61626364u, 0x91929394u
};

/* Where RSX local memory starts, and the 256 MiB area below it. */
#define SEAM      0xC0000000ul
#define SEAM_AREA 0xB0000000ul
#define AREA_SIZE 0x10000000ul
#define MIB       0x100000ul
#define KEYLESS   0xFFFF000000000000ull
#define FLAG_1M   0x400
#define PROT_RW   0x40000
#define AREA_TRIES 8
#define CMD_SIZE  0x10000

struct setup {
    unsigned long long r28_31[4];
    unsigned long long r9;
    unsigned long long xer;
    unsigned long long r0;
    unsigned long long start;
};

/* Where a case's access starts: a byte of the window, or a number of
 * bytes ahead of the end of the page or ahead of RSX local memory. */
#define WINDOW(at)  (0x000 + (at))
#define PAGE(ahead) (0x100 + (ahead))
#define RSX(ahead)  (0x200 + (ahead))
#define START_KIND(start) ((start) & ~0xFFu)

/* X(case, instruction word, r28, r29, r30, r31, r9, XER, start). XER
 * holds the byte count of an lswx. */
#define CASES(X) \
    /* lmw r28,0(r30) */ \
    X(0, "0xBB9E0000", PRESET(28), PRESET(29), AT, PRESET(31), 0, 0, WINDOW(0)) \
    /* lmw r28,0(r28) */ \
    X(1, "0xBB9C0000", AT, PRESET(29), PRESET(30), PRESET(31), 0, 0, WINDOW(0)) \
    /* lswi r28,r30,16 */ \
    X(2, "0x7F9E84AA", PRESET(28), PRESET(29), AT, PRESET(31), 0, 0, WINDOW(0)) \
    /* lswi r28,r30,10: RA is the last register, loaded in part */ \
    X(3, "0x7F9E54AA", PRESET(28), PRESET(29), AT, PRESET(31), 0, 0, WINDOW(0)) \
    /* lswi r28,r28,16 */ \
    X(4, "0x7F9C84AA", AT, PRESET(29), PRESET(30), PRESET(31), 0, 0, WINDOW(0)) \
    /* lswx r28,r30,r9 */ \
    X(5, "0x7F9E4C2A", PRESET(28), PRESET(29), AT, PRESET(31), 0, 16, WINDOW(0)) \
    /* lswx r28,0,r30: only RB is in the range */ \
    X(6, "0x7F80F42A", PRESET(28), PRESET(29), AT, PRESET(31), 0, 16, WINDOW(0)) \
    /* lswx r28,r31,r29: RB is ahead of RA */ \
    X(7, "0x7F9FEC2A", PRESET(28), 0, PRESET(30), AT, 0, 16, WINDOW(0)) \
    /* lswx r28,r29,r31: RA is ahead of RB */ \
    X(8, "0x7F9DFC2A", PRESET(28), AT, PRESET(30), 0, 0, 16, WINDOW(0)) \
    /* lswx r28,r28,r9 */ \
    X(9, "0x7F9C4C2A", AT, PRESET(29), PRESET(30), PRESET(31), 0, 16, WINDOW(0)) \
    /* lswx r28,0,r28 */ \
    X(10, "0x7F80E42A", AT, PRESET(29), PRESET(30), PRESET(31), 0, 16, WINDOW(0)) \
    /* lmw r28,0(r30), the word for r29 not mapped */ \
    X(11, "0xBB9E0000", PRESET(28), PRESET(29), AT, PRESET(31), 0, 0, PAGE(4)) \
    /* lswi r28,r30,16, the bytes for r29 not mapped */ \
    X(12, "0x7F9E84AA", PRESET(28), PRESET(29), AT, PRESET(31), 0, 0, PAGE(4)) \
    /* lswi r28,r30,16, the last two bytes for r28 not mapped */ \
    X(13, "0x7F9E84AA", PRESET(28), PRESET(29), AT, PRESET(31), 0, 0, PAGE(2)) \
    /* lmw r28,0(r9), a valid form, the word for r29 not mapped */ \
    X(14, "0xBB890000", PRESET(28), PRESET(29), PRESET(30), PRESET(31), AT, 0, PAGE(4)) \
    /* lswi r28,r9,16, a valid form, the bytes for r29 not mapped */ \
    X(15, "0x7F8984AA", PRESET(28), PRESET(29), PRESET(30), PRESET(31), AT, 0, PAGE(4)) \
    /* lswx r28,0,r9, a valid form, the bytes for r29 not mapped */ \
    X(16, "0x7F804C2A", PRESET(28), PRESET(29), PRESET(30), PRESET(31), AT, 16, PAGE(4)) \
    /* lswi r28,r9,16, a valid form, the last two bytes for r28 not mapped */ \
    X(17, "0x7F8984AA", PRESET(28), PRESET(29), PRESET(30), PRESET(31), AT, 0, PAGE(2)) \
    /* lswx r31,0,r9, 8 bytes: r0 follows r31, and RA is r0 */ \
    X(18, "0x7FE04C2A", PRESET(28), PRESET(29), PRESET(30), PRESET(31), AT, 8, WINDOW(0)) \
    /* lswi r30,r9,16, a valid form: r30, r31, r0, and r1 not mapped */ \
    X(19, "0x7FC984AA", PRESET(28), PRESET(29), PRESET(30), PRESET(31), AT, 0, PAGE(12)) \
    /* lswx r28,r30,r9, the bytes for r29 not mapped */ \
    X(20, "0x7F9E4C2A", PRESET(28), PRESET(29), AT, PRESET(31), 0, 16, PAGE(4)) \
    /* lswx r28,0,r30, the bytes for r29 not mapped */ \
    X(21, "0x7F80F42A", PRESET(28), PRESET(29), AT, PRESET(31), 0, 16, PAGE(4)) \
    /* lswx r28,r30,r9, the last two bytes for r28 not mapped */ \
    X(22, "0x7F9E4C2A", PRESET(28), PRESET(29), AT, PRESET(31), 0, 16, PAGE(2)) \
    /* lswx r28,0,r9, a valid form, the last two bytes for r28 not mapped */ \
    X(23, "0x7F804C2A", PRESET(28), PRESET(29), PRESET(30), PRESET(31), AT, 16, PAGE(2)) \
    /* lmw r28,0(r9), a valid form, the word for r29 in local memory */ \
    X(24, "0xBB890000", PRESET(28), PRESET(29), PRESET(30), PRESET(31), AT, 0, RSX(4)) \
    /* lswi r28,r9,16, a valid form, the bytes for r29 in local memory */ \
    X(25, "0x7F8984AA", PRESET(28), PRESET(29), PRESET(30), PRESET(31), AT, 0, RSX(4)) \
    /* lswx r28,0,r9, a valid form, the bytes for r29 in local memory */ \
    X(26, "0x7F804C2A", PRESET(28), PRESET(29), PRESET(30), PRESET(31), AT, 16, RSX(4)) \
    /* lmw r28,0(r30), the word for r29 in local memory */ \
    X(27, "0xBB9E0000", PRESET(28), PRESET(29), AT, PRESET(31), 0, 0, RSX(4)) \
    /* lswi r28,r9,16, a valid form, the last two bytes for r28 in local memory */ \
    X(28, "0x7F8984AA", PRESET(28), PRESET(29), PRESET(30), PRESET(31), AT, 0, RSX(2)) \
    /* lswx r28,0,r9, a valid form, the last two bytes for r28 in local memory */ \
    X(29, "0x7F804C2A", PRESET(28), PRESET(29), PRESET(30), PRESET(31), AT, 16, RSX(2)) \
    /* lswi r28,r9,16, a valid form, the last two bytes for r29 in local memory */ \
    X(30, "0x7F8984AA", PRESET(28), PRESET(29), PRESET(30), PRESET(31), AT, 0, RSX(6)) \
    /* lswi r28,r9,16, a valid form, at each distance ahead of the hole */ \
    VALID_LSWI(X, 31, PAGE(1)) \
    VALID_LSWI(X, 32, PAGE(3)) \
    VALID_LSWI(X, 33, PAGE(5)) \
    VALID_LSWI(X, 34, PAGE(6)) \
    VALID_LSWI(X, 35, PAGE(7)) \
    VALID_LSWI(X, 36, PAGE(9)) \
    VALID_LSWI(X, 37, PAGE(10)) \
    VALID_LSWI(X, 38, PAGE(11)) \
    VALID_LSWI(X, 39, PAGE(13)) \
    VALID_LSWI(X, 40, PAGE(14)) \
    VALID_LSWI(X, 41, PAGE(15)) \
    /* the same load at each distance ahead of local memory */ \
    VALID_LSWI(X, 42, RSX(1)) \
    VALID_LSWI(X, 43, RSX(3)) \
    VALID_LSWI(X, 44, RSX(5)) \
    VALID_LSWI(X, 45, RSX(7)) \
    VALID_LSWI(X, 46, RSX(9)) \
    VALID_LSWI(X, 47, RSX(10)) \
    VALID_LSWI(X, 48, RSX(11)) \
    VALID_LSWI(X, 49, RSX(13)) \
    VALID_LSWI(X, 50, RSX(14)) \
    VALID_LSWI(X, 51, RSX(15)) \
    /* lswx r28,0,r9, a valid form */ \
    X(52, "0x7F804C2A", PRESET(28), PRESET(29), PRESET(30), PRESET(31), AT, 16, PAGE(6)) \
    X(53, "0x7F804C2A", PRESET(28), PRESET(29), PRESET(30), PRESET(31), AT, 16, RSX(6)) \
    /* lswi r28,r30,16, from each unaligned byte of the window's first word */ \
    X(54, "0x7F9E84AA", PRESET(28), PRESET(29), AT, PRESET(31), 0, 0, WINDOW(1)) \
    X(55, "0x7F9E84AA", PRESET(28), PRESET(29), AT, PRESET(31), 0, 0, WINDOW(2)) \
    X(56, "0x7F9E84AA", PRESET(28), PRESET(29), AT, PRESET(31), 0, 0, WINDOW(3)) \
    /* lswi r28,r9 of 2 to 11 bytes, whose last register can be a part */ \
    LSWI_R9(X, 57, "0x7F8914AA", PAGE(1)) /* 2 bytes */ \
    LSWI_R9(X, 58, "0x7F891CAA", PAGE(1)) \
    LSWI_R9(X, 59, "0x7F8924AA", PAGE(1)) \
    LSWI_R9(X, 60, "0x7F891CAA", PAGE(2)) /* 3 bytes */ \
    LSWI_R9(X, 61, "0x7F8924AA", PAGE(2)) \
    LSWI_R9(X, 62, "0x7F8924AA", PAGE(3)) /* 4 bytes */ \
    LSWI_R9(X, 63, "0x7F892CAA", PAGE(4)) /* 5 bytes */ \
    LSWI_R9(X, 64, "0x7F8934AA", PAGE(4)) \
    LSWI_R9(X, 65, "0x7F893CAA", PAGE(4)) \
    LSWI_R9(X, 66, "0x7F8934AA", PAGE(5)) /* 6 bytes */ \
    LSWI_R9(X, 67, "0x7F893CAA", PAGE(5)) \
    LSWI_R9(X, 68, "0x7F8944AA", PAGE(5)) \
    LSWI_R9(X, 69, "0x7F894CAA", PAGE(5)) \
    LSWI_R9(X, 70, "0x7F893CAA", PAGE(6)) /* 7 bytes */ \
    LSWI_R9(X, 71, "0x7F8944AA", PAGE(6)) \
    LSWI_R9(X, 72, "0x7F894CAA", PAGE(6)) \
    LSWI_R9(X, 73, "0x7F8954AA", PAGE(6)) \
    LSWI_R9(X, 74, "0x7F8944AA", PAGE(7)) /* 8 bytes */ \
    LSWI_R9(X, 75, "0x7F894CAA", PAGE(7)) \
    LSWI_R9(X, 76, "0x7F8954AA", PAGE(7)) \
    LSWI_R9(X, 77, "0x7F895CAA", PAGE(7)) \
    /* lswi r28,r30,16, with 8 bytes ahead of the collision */ \
    X(78, "0x7F9E84AA", PRESET(28), PRESET(29), AT, PRESET(31), 0, 0, PAGE(5)) \
    X(79, "0x7F9E84AA", PRESET(28), PRESET(29), AT, PRESET(31), 0, 0, PAGE(6)) \
    X(80, "0x7F9E84AA", PRESET(28), PRESET(29), AT, PRESET(31), 0, 0, PAGE(7)) \
    X(81, "0x7F9E84AA", PRESET(28), PRESET(29), AT, PRESET(31), 0, 0, PAGE(9)) \
    X(82, "0x7F9E84AA", PRESET(28), PRESET(29), AT, PRESET(31), 0, 0, PAGE(10)) \
    X(83, "0x7F9E84AA", PRESET(28), PRESET(29), AT, PRESET(31), 0, 0, PAGE(11)) \
    /* lswx r28,0,r9 of 5 to 10 bytes */ \
    LSWX_R9(X, 84, 5, PAGE(4)) \
    LSWX_R9(X, 85, 6, PAGE(4)) \
    LSWX_R9(X, 86, 7, PAGE(4)) \
    LSWX_R9(X, 87, 6, PAGE(5)) \
    LSWX_R9(X, 88, 7, PAGE(5)) \
    LSWX_R9(X, 89, 8, PAGE(5)) \
    LSWX_R9(X, 90, 7, PAGE(6)) \
    LSWX_R9(X, 91, 8, PAGE(6)) \
    LSWX_R9(X, 92, 10, PAGE(9)) \
    /* the same two loads of 5 to 8 bytes, ahead of local memory */ \
    LSWI_R9(X, 93, "0x7F892CAA", RSX(4)) \
    LSWI_R9(X, 94, "0x7F8934AA", RSX(4)) \
    LSWI_R9(X, 95, "0x7F893CAA", RSX(4)) \
    LSWI_R9(X, 96, "0x7F8934AA", RSX(5)) \
    LSWI_R9(X, 97, "0x7F893CAA", RSX(5)) \
    LSWI_R9(X, 98, "0x7F8944AA", RSX(5)) \
    LSWI_R9(X, 99, "0x7F893CAA", RSX(6)) \
    LSWI_R9(X, 100, "0x7F8944AA", RSX(6)) \
    LSWX_R9(X, 101, 5, RSX(4)) \
    LSWX_R9(X, 102, 6, RSX(4)) \
    LSWX_R9(X, 103, 7, RSX(4)) \
    LSWX_R9(X, 104, 6, RSX(5)) \
    LSWX_R9(X, 105, 7, RSX(5)) \
    LSWX_R9(X, 106, 8, RSX(5)) \
    LSWX_R9(X, 107, 7, RSX(6)) \
    LSWX_R9(X, 108, 8, RSX(6)) \
    /* lswi r28,r30,16, ahead of local memory */ \
    IN_R30(X, 109, "0x7F9E84AA", 0, RSX(2)) \
    IN_R30(X, 110, "0x7F9E84AA", 0, RSX(4)) \
    IN_R30(X, 111, "0x7F9E84AA", 0, RSX(5)) \
    IN_R30(X, 112, "0x7F9E84AA", 0, RSX(6)) \
    IN_R30(X, 113, "0x7F9E84AA", 0, RSX(7)) \
    IN_R30(X, 114, "0x7F9E84AA", 0, RSX(8)) \
    IN_R30(X, 115, "0x7F9E84AA", 0, RSX(9)) \
    /* lswx r28,r30,r9, ahead of local memory */ \
    IN_R30(X, 116, "0x7F9E4C2A", 16, RSX(2)) \
    IN_R30(X, 117, "0x7F9E4C2A", 16, RSX(4)) \
    IN_R30(X, 118, "0x7F9E4C2A", 16, RSX(5)) \
    IN_R30(X, 119, "0x7F9E4C2A", 16, RSX(6)) \
    IN_R30(X, 120, "0x7F9E4C2A", 16, RSX(7)) \
    IN_R30(X, 121, "0x7F9E4C2A", 16, RSX(8)) \
    IN_R30(X, 122, "0x7F9E4C2A", 16, RSX(9)) \
    /* lswx r28,0,r30, ahead of local memory */ \
    IN_R30(X, 123, "0x7F80F42A", 16, RSX(2)) \
    IN_R30(X, 124, "0x7F80F42A", 16, RSX(4)) \
    IN_R30(X, 125, "0x7F80F42A", 16, RSX(5)) \
    IN_R30(X, 126, "0x7F80F42A", 16, RSX(6)) \
    IN_R30(X, 127, "0x7F80F42A", 16, RSX(7)) \
    IN_R30(X, 128, "0x7F80F42A", 16, RSX(8)) \
    IN_R30(X, 129, "0x7F80F42A", 16, RSX(9)) \
    /* lswx r28,r30,r9, unaligned */ \
    IN_R30(X, 130, "0x7F9E4C2A", 16, WINDOW(1)) \
    IN_R30(X, 131, "0x7F9E4C2A", 16, WINDOW(2)) \
    IN_R30(X, 132, "0x7F9E4C2A", 16, WINDOW(3)) \
    IN_R30(X, 133, "0x7F9E4C2A", 16, PAGE(5)) \
    IN_R30(X, 134, "0x7F9E4C2A", 16, PAGE(6)) \
    IN_R30(X, 135, "0x7F9E4C2A", 16, PAGE(7)) \
    IN_R30(X, 136, "0x7F9E4C2A", 16, PAGE(9)) \
    /* lswx r28,0,r30, unaligned */ \
    IN_R30(X, 137, "0x7F80F42A", 16, WINDOW(1)) \
    IN_R30(X, 138, "0x7F80F42A", 16, WINDOW(2)) \
    IN_R30(X, 139, "0x7F80F42A", 16, WINDOW(3)) \
    IN_R30(X, 140, "0x7F80F42A", 16, PAGE(5)) \
    IN_R30(X, 141, "0x7F80F42A", 16, PAGE(6)) \
    IN_R30(X, 142, "0x7F80F42A", 16, PAGE(7)) \
    IN_R30(X, 143, "0x7F80F42A", 16, PAGE(9))
/* One case of an lswi of r28 on from r9. */
#define LSWI_R9(X, c, word, start) \
    X(c, word, PRESET(28), PRESET(29), PRESET(30), PRESET(31), AT, 0, start)
/* One case of lswx r28,0,r9. */
#define LSWX_R9(X, c, count, start) \
    X(c, "0x7F804C2A", PRESET(28), PRESET(29), PRESET(30), PRESET(31), AT, count, start)
/* One case of a load that starts at r30, with r9 at zero. */
#define IN_R30(X, c, word, count, start) \
    X(c, word, PRESET(28), PRESET(29), AT, PRESET(31), 0, count, start)
/* The same with a count of 16. */
#define VALID_LSWI(X, c, start) LSWI_R9(X, c, "0x7F8984AA", start)

struct sys_event {
    unsigned long long source;
    unsigned long long data1;
    unsigned long long data2;
    unsigned long long data3;
};

/* sys_event_queue_attribute_t: protocol@0 (FIFO), type@4 (PPU queue),
 * name@8. */
static const unsigned int queue_attr[4] __attribute__((aligned(8))) = { 1, 1, 0, 0 };

static struct setup setups[CASE_COUNT] = {
#define X(c, word, r28, r29, r30, r31, r9, xer, start) \
    { { (r28), (r29), (r30), (r31) }, (r9), (xer), PRESET(0), (start) },
    CASES(X)
#undef X
};

/* The label on each case's load, in child(). */
#define X(c, word, r28, r29, r30, r31, r9, xer, start) \
    extern const unsigned int kept_case_##c[];
CASES(X)
#undef X
static const unsigned int *const load_at[CASE_COUNT] = {
#define X(c, word, r28, r29, r30, r31, r9, xer, start) kept_case_##c,
    CASES(X)
#undef X
};

/* r2, which the link sets TOC_BIAS bytes past the start of the TOC. The
 * TOC lies in the last page of the program's first group of segments, at
 * 0x20000 in this build. */
static unsigned long toc_pointer(void)
{
    unsigned long r2;
    __asm__ volatile("mr %0, 2" : "=r"(r2));
    return r2;
}

static volatile unsigned int result[WORDS] __attribute__((aligned(128)));
static volatile unsigned char window[64] __attribute__((aligned(128)));
static volatile unsigned int passed[CASE_COUNT];
static struct cg_thread_param param[CASE_COUNT] __attribute__((aligned(8)));
static unsigned long long tid[CASE_COUNT];
static volatile unsigned int queue_id __attribute__((aligned(8)));
static volatile unsigned long long attribute[16] __attribute__((aligned(16)));
static struct sys_event event __attribute__((aligned(8)));
static volatile unsigned int event_count __attribute__((aligned(8)));
static unsigned int thread_ref[4] __attribute__((aligned(16)));
static unsigned int selector[2] __attribute__((aligned(8)));
static volatile unsigned long long out[2] __attribute__((aligned(16)));
static volatile unsigned int control[6] __attribute__((aligned(16)));
static int prio;
static gcmContextData *context;
static volatile unsigned int mapped __attribute__((aligned(8)));
static volatile unsigned int segment __attribute__((aligned(8)));
static int area_held, segment_held, segment_mapped;

static void progress(unsigned int step)
{
    result[0] = PROGRESS;
    result[1] = step;
    CGOV_OUT_FILE_WRITE(result, sizeof(result));
}

static void put64(unsigned int at, unsigned long long v)
{
    result[at] = (unsigned int)(v >> 32);
    result[at + 1] = (unsigned int)v;
}

/* One copy only: the asm defines a label for each case. */
static void __attribute__((noinline, noclone)) child(u64 c)
{
    const struct setup *s = &setups[c];

    switch (c) {
#define X(n, word, r28, r29, r30, r31, r9, xer, start) \
    case n: \
        __asm__ volatile( \
            "ld 0, 40(%0)\n\t" \
            "mtxer 0\n\t" \
            "ld 28, 0(%0)\n\t" \
            "ld 29, 8(%0)\n\t" \
            "ld 30, 16(%0)\n\t" \
            "ld 31, 24(%0)\n\t" \
            "ld 9, 32(%0)\n\t" \
            "ld 0, 48(%0)\n\t" \
            ".globl kept_case_" #n "\n" \
            "kept_case_" #n ":\n\t" \
            ".long " word "\n\t" \
            : : "b"(s) \
            : "r0", "r9", "r28", "r29", "r30", "r31", "xer", "memory"); \
        break;
    CASES(X)
#undef X
    }
    passed[c] = 1;
    __sync_synchronize();
    syscall1_noreturn(SYS_PPU_THREAD_EXIT, 0);
    for (;;) { }
}

/* One register of a PPU thread through 906. The first call polls until
 * the thread has stopped. */
static unsigned int read_register(unsigned long long id, unsigned int reg_class,
                                  unsigned int index, unsigned long long *value)
{
    unsigned int polls;
    unsigned int rc = NOT_STOPPED;

    thread_ref[0] = 0; /* a PPU thread */
    thread_ref[1] = 0;
    thread_ref[2] = (unsigned int)(id >> 32);
    thread_ref[3] = (unsigned int)id;
    selector[0] = reg_class;
    selector[1] = index;
    out[0] = out[1] = 0;
    for (polls = 0; polls < STOP_POLLS && rc == NOT_STOPPED; polls++) {
        if (polls)
            (void)syscall1_s32(SYS_TIMER_USLEEP, POLL_US);
        rc = (unsigned int)syscall3_s32(DBG_READ_THREAD_REGISTER, EA(thread_ref),
                                        EA(selector), EA(out));
    }
    *value = out[0];
    return rc;
}

/* Takes one event from the queue, if it holds one. */
static unsigned int take_event(void)
{
    event_count = 0;
    memset(&event, 0, sizeof(event));
    (void)syscall4_s32(SYS_EVENT_QUEUE_TRYRECEIVE, queue_id, EA(&event), 1,
                       EA(&event_count));
    return event_count;
}

/* Creates case c's child and reads the registers of the stopped child. */
static void observe_case(unsigned int c, unsigned long ea)
{
    const unsigned int at = HEADER_WORDS + CASE_WORDS * c;
    unsigned long long value = 0;
    unsigned int i, polls, rc, first;
    unsigned int arrived = 0;

    result[at + 19] = (unsigned int)ea;
    result[at + 21] = SKIP;
    for (i = 0; i < 4; i++) {
        if (setups[c].r28_31[i] == AT)
            setups[c].r28_31[i] = ea;
    }
    if (setups[c].r9 == AT)
        setups[c].r9 = ea;

    progress(16 * c + 2);
    result[at] = (unsigned int)cgov_ppu_thread_create(
        &tid[c], make_thread_param(&param[c], (const void *)&child), c, 0,
        CHILD_PRIO, STACK_SIZE, THREAD_JOINABLE, 0);
    if (result[at] != 0)
        return;

    progress(16 * c + 3);
    for (polls = 0; polls < EVENT_POLLS && !arrived && !passed[c]; polls++) {
        (void)syscall1_s32(SYS_TIMER_USLEEP, POLL_US);
        arrived = take_event();
    }
    result[at + 20] = passed[c];
    if (!arrived)
        return;
    result[at + 1] = 1;
    put64(at + 2, event.source);
    put64(at + 4, event.data1);
    result[at + 6] = event.data2 == tid[c];
    put64(at + 7, event.data3);

    progress(16 * c + 4);
    first = read_register(tid[c], CLASS_PC, 0, &value);
    result[at + 9] = value == EA(load_at[c]) ? 1 : (unsigned int)value;
    for (i = 0; i < 4; i++) {
        rc = read_register(tid[c], CLASS_GPR, 28 + i, &value);
        put64(at + 11 + 2 * i, value);
        if (first == 0)
            first = rc;
    }
    rc = read_register(tid[c], CLASS_GPR, 0, &value);
    put64(at + 24, value);
    result[at + 10] = first ? first : rc;
}

/* Continues case c's stopped child, now with no event queue to stop it. */
static void continue_child(unsigned int c)
{
    const unsigned int at = HEADER_WORDS + CASE_WORDS * c;

    if (result[at + 1]) {
        progress(16 * c + 6);
        memset((void *)control, 0, sizeof(control));
        control[2] = (unsigned int)(tid[c] >> 32);
        control[3] = (unsigned int)tid[c];
        control[4] = SKIP;
        result[at + 21] = (unsigned int)syscall2_s32(DBG_CONTINUE_THREADS, EA(control), 1);
        result[at + 22] = control[4];
        (void)syscall1_s32(SYS_TIMER_USLEEP, SETTLE_US);
    }
    result[at + 23] = (unsigned int)syscall2_s32(SYS_PPU_THREAD_GET_PRIORITY, tid[c],
                                                 EA(&prio));
}

/* Runs case c from its 944 to the end of its child. Returns 0 if the
 * next case must not run. */
static int run_case(unsigned int c, unsigned long ea)
{
    const unsigned int at = HEADER_WORDS + CASE_WORDS * c;
    unsigned int i;

    progress(16 * c + 1);
    result[4] = (unsigned int)syscall1_s32(DBG_INITIALIZE_PPU_EXCEPTION_HANDLER, queue_id);
    if (result[4] != 0)
        return 0;
    observe_case(c, ea);

    progress(16 * c + 5);
    result[5] = (unsigned int)syscall1_s32(DBG_FINALIZE_PPU_EXCEPTION_HANDLER, queue_id);
    if (result[5] != 0)
        return 0;
    for (i = 0; i < DRAIN_LIMIT && take_event(); i++) { }
    if (result[at] != 0)
        return 0;
    continue_child(c);
    return result[at + 1] && result[at + 21] == 0 && result[at + 22] == 0;
}

/* Stores `words` in the last words ahead of `end`, and records what they
 * then hold from result word `at` on. */
static void write_tail(unsigned long end, const unsigned int *words, unsigned int at)
{
    volatile unsigned int *const tail = (volatile unsigned int *)(end - 4 * TAIL_WORDS);
    unsigned int i;

    for (i = 0; i < TAIL_WORDS; i++) {
        tail[i] = words[i];
        result[at + i] = tail[i];
    }
}

/* Brings up the RSX and maps the segment that ends at SEAM. Returns the
 * step that failed, or 0. */
static unsigned int map_seam(void)
{
    sys_mem_addr_t host = 0;
    unsigned int got[AREA_TRIES];
    unsigned int i, held = 0;
    unsigned int rc;

    rc = (unsigned int)sysMemoryAllocate(MIB, SYS_MEMORY_PAGE_SIZE_1M, &host);
    result[13] = rc;
    if (rc != 0)
        return 1;
    rc = (unsigned int)rsxInit(&context, CMD_SIZE, MIB, (void *)(unsigned long)host);
    result[13] = rc;
    if (rc != 0)
        return 2;

    /* Reserve areas until the one at SEAM_AREA, and free the others. */
    for (i = 0; i < AREA_TRIES && !area_held; i++) {
        mapped = 0;
        rc = (unsigned int)sc(SYS_MMAPPER_ALLOCATE_ADDRESS, AREA_SIZE, FLAG_1M, AREA_SIZE,
                              EA(&mapped));
        result[13] = rc;
        if (rc != 0)
            break;
        if (mapped == SEAM_AREA)
            area_held = 1;
        else
            got[held++] = mapped;
    }
    for (i = 0; i < held; i++)
        sc(SYS_MMAPPER_FREE_ADDRESS, got[i], 0, 0, 0);
    if (!area_held)
        return rc != 0 ? 3 : 4;

    rc = (unsigned int)sc(SYS_MMAPPER_ALLOCATE_SHM, KEYLESS, MIB, FLAG_1M, EA(&segment));
    result[13] = rc;
    if (rc != 0)
        return 5;
    segment_held = 1;
    rc = (unsigned int)sc(SYS_MMAPPER_MAP_SHM, SEAM - MIB, segment, PROT_RW, 0);
    result[13] = rc;
    if (rc != 0)
        return 6;
    segment_mapped = 1;
    write_tail(SEAM, SEAM_WORDS, SEAM_AT);
    return 0;
}

/* Undoes what map_seam mapped. The process exit ends the RSX context. */
static void unmap_seam(void)
{
    unsigned int rc = 0;

    if (segment_mapped)
        rc = (unsigned int)sc(SYS_MMAPPER_UNMAP_SHM, SEAM - MIB, EA(&mapped), 0, 0);
    result[15] = rc;
    if (segment_held)
        rc = (unsigned int)sc(SYS_MMAPPER_FREE_SHM, segment, 0, 0, 0);
    if (result[15] == 0)
        result[15] = rc;
    if (area_held)
        rc = (unsigned int)sc(SYS_MMAPPER_FREE_ADDRESS, SEAM_AREA, 0, 0, 0);
    if (result[15] == 0)
        result[15] = rc;
}

int main(void)
{
    /* The end of the page that holds the start of the TOC. */
    const unsigned long edge = ((toc_pointer() - TOC_BIAS) | (PAGE_SIZE - 1)) + 1;
    int page_cases;
    int go_on = 1;
    unsigned int c, i;

    memset((void *)result, 0, sizeof(result));
    memset((void *)passed, 0, sizeof(passed));
    for (i = 0; i < sizeof(window); i++)
        window[i] = (unsigned char)(0x10 + i);

    progress(STEP_SETUP);
    result[4] = result[5] = SKIP;
    for (c = 0; c < CASE_COUNT; c++)
        result[HEADER_WORDS + CASE_WORDS * c] = SKIP;
    result[2] = (unsigned int)syscall2_s32(SYS_MEMORY_GET_PAGE_ATTRIBUTE, edge - 4,
                                           EA(attribute));
    result[7] = (unsigned int)syscall2_s32(SYS_MEMORY_GET_PAGE_ATTRIBUTE, edge, EA(attribute));
    result[12] = SKIP;
    for (i = 0; i < TAIL_WORDS; i++)
        result[EDGE_AT + i] = result[SEAM_AT + i] = SKIP;
    page_cases = result[2] == 0 && result[7] != 0;
    if (page_cases)
        write_tail(edge, EDGE_WORDS, EDGE_AT);

    result[3] = (unsigned int)syscall4_s32(SYS_EVENT_QUEUE_CREATE, EA(&queue_id),
                                           EA(queue_attr), 0, 32);
    if (result[3] != 0)
        goto done;
    progress(STEP_FIRST_945);
    result[9] = (unsigned int)syscall1_s32(DBG_FINALIZE_PPU_EXCEPTION_HANDLER, queue_id);
    if (result[9] == NOT_ARRANGED) {
        for (c = 0; c < CASE_LIMIT && go_on; c++) {
            const unsigned int start = (unsigned int)setups[c].start;
            const unsigned long distance = start & 0xFF;
            if (START_KIND(start) == RSX(0) && result[12] == SKIP) {
                progress(STEP_RSX);
                result[12] = map_seam();
            }
            if (START_KIND(start) == WINDOW(0))
                go_on = run_case(c, (unsigned long)window + distance);
            else if (START_KIND(start) == PAGE(0) && page_cases)
                go_on = run_case(c, edge - distance);
            else if (START_KIND(start) == RSX(0) && result[12] == 0)
                go_on = run_case(c, SEAM - distance);
        }
        unmap_seam();
    }
    result[6] = (unsigned int)syscall2_s32(SYS_EVENT_QUEUE_DESTROY, queue_id, 0);
done:
    result[0] = DONE;
    result[1] = 0;
    cgov_write_frame(result, sizeof(result));
    return 0;
}
