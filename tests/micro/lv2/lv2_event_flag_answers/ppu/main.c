/* PPU program: what the LV2 event flag calls answer when they are
 * refused, and the arithmetic of set, clear and get on wide 64-bit
 * patterns. One thread, the primordial one; it creates no thread.
 *
 * The calls, by raw LV2 system call number out of cgov_lv2_syscalls.h:
 * sys_event_flag_create (82), destroy (83), wait (85), trywait (86),
 * set (87), clear (118), cancel (132) and get (139). Argument order,
 * one 64-bit register each:
 *   create  (u32 *id, const attr *, u64 init)
 *   destroy (u32 id)
 *   wait    (u32 id, u64 bitptn, u64 mode, u64 *result, u64 timeout_us)
 *   trywait (u32 id, u64 bitptn, u64 mode, u64 *result)
 *   set     (u32 id, u64 bitptn)
 *   clear   (u32 id, u64 bitptn)
 *   cancel  (u32 id, u32 *count)
 *   get     (u32 id, u64 *value)
 * The id output and the cancel count output are 32-bit words; the
 * result and value outputs are 64-bit words.
 *
 * Every output word is preset to an output sentinel before its call, so
 * that "the kernel did not write it" is visible in the frame. A refused
 * call that a class expects to be refused is a recorded answer, not a
 * failed step: only a call the rest of the probe depends on can set
 * A_FAIL_STEP.
 *
 * ppu/slots.h names every slot of the frame; the manifest's layout
 * comment repeats the list with its meanings. Each wait carries a
 * finite timeout, so no case of this probe can hang.
 */

#include <string.h>

#include <sys/process.h>
#include <lv2/thread.h>
#include <sys/tty.h>

#include "cgov_out.h"
#include "cgov_lv2.h"
#include "cgov_ppu.h"

#include "slots.h"

SYS_PROCESS_PARAM(1001, 0x10000)

/* An id no create returned. Its high half is not an LV2 object type, so
 * every call below only looks it up and refuses it. */
#define BAD_ID 0x12345678ULL

/* The wait mode word: low nibble 1 (AND) or 2 (OR); high nibble empty,
 * 0x10 (clear the requested bits on a match) or 0x20 (clear the whole
 * value on a match). */
#define MODE_AND        0x01ULL
#define MODE_OR         0x02ULL
#define MODE_CLEAR_REQ  0x10ULL
#define MODE_ALL_BITS   0xFFFFFFFFFFFFFFFFULL
#define MODE_AND_OR_CLR (MODE_CLEAR_REQ | MODE_AND | MODE_OR)

/* Finite, so that a wait that the kernel does not satisfy at once ends
 * as a recorded timeout instead of a hang. */
#define TIMEOUT_US 100000ULL

#define ALL_ONES 0xFFFFFFFFFFFFFFFFULL

/* Flag A: a wide initial value, bits in both 32-bit halves and the top
 * and bottom bits of the doubleword among them. */
#define INIT_A  0x8000000100000001ULL
#define SUBSET_A 0x0000000100000000ULL

/* Flag D and the clearing OR trywait of class 15: the pattern is a
 * subset of the value, so a clear of just the requested bits leaves
 * 0x8000000100000001 and a clear of the whole value leaves 0. */
#define VAL_D   0x8000000300000005ULL
#define PTN_D   0x0000000200000004ULL

#define VAL_E   0x0000000100000010ULL
#define SET_E1  0x8000000000000001ULL
#define SET_E2  0x00000000F0000000ULL
#define SET_E3  0x0000000200000020ULL

/* Flag F and the clear pattern of class 21. Masking in either direction
 * gives a different answer: VAL_F & PTN_F is 0xF0F000000F0F0000 and
 * VAL_F & ~PTN_F is 0x0000F0F000000F0F. */
#define VAL_F   0xF0F0F0F00F0F0F0FULL
#define PTN_F   0xFFFF0000FFFF0000ULL

#define VAL_G   0x00FF00FF00FF00FFULL
#define VAL_H   0x00FF00FF00FF00FFULL

static volatile unsigned char result_buf[CGEF_RESULT_BYTES] __attribute__((aligned(128)));

CGOV_DEFINE_PUT(result_buf)

static u64 slot_get(unsigned slot)
{
    u64 v = 0;
    unsigned i;
    for (i = 0; i < 8; i++)
        v = (v << 8) | result_buf[slot * 8 + i];
    return v;
}

/* The 32-byte event flag attribute block, big-endian: protocol at 0,
 * pshared at 4, ipc_key at 8, flags at 16, type at 20 and an 8-byte
 * name at 24. */
struct ef_attr {
    unsigned int protocol;
    unsigned int pshared;
    unsigned long long ipc_key;
    unsigned int flags;
    unsigned int type;
    char name[8];
};

typedef char ef_attr_is_32_bytes[sizeof(struct ef_attr) == 32 ? 1 : -1];

#define EF_PROTOCOL_FIFO 1u
#define EF_PROTOCOL_PRIO 2u
#define EF_NOT_PSHARED   0x200u
#define EF_TYPE_MANY     0x20000u

static struct ef_attr attr_many = {
    EF_PROTOCOL_PRIO, EF_NOT_PSHARED, 0, 0, EF_TYPE_MANY,
    { 'c', 'g', 'e', 'f', 'a', 'n', 's', 0 }
};
static struct ef_attr attr_zero;

/* The kernel's output words. Each is preset to its sentinel right
 * before the call that may write it. */
static unsigned int out_id;
static unsigned int out_count;
static unsigned long long out_value;
static unsigned long long out_res;

#define EA(p) ((u64)(unsigned long)(p))

static s32 ef_create(unsigned int *id, const struct ef_attr *attr, u64 init)
{
    return syscall3_s32(SYS_EVENT_FLAG_CREATE, EA(id), EA(attr), init);
}

static s32 ef_destroy(u64 id)
{
    return syscall1_s32(SYS_EVENT_FLAG_DESTROY, id);
}

static s32 ef_wait(u64 id, u64 ptn, u64 mode, volatile unsigned long long *res, u64 tmo)
{
    return syscall5_s32(SYS_EVENT_FLAG_WAIT, id, ptn, mode, EA(res), tmo);
}

static s32 ef_trywait(u64 id, u64 ptn, u64 mode, volatile unsigned long long *res)
{
    return syscall4_s32(SYS_EVENT_FLAG_TRYWAIT, id, ptn, mode, EA(res));
}

static s32 ef_set(u64 id, u64 ptn)
{
    return syscall2_s32(SYS_EVENT_FLAG_SET, id, ptn);
}

static s32 ef_clear(u64 id, u64 ptn)
{
    return syscall2_s32(SYS_EVENT_FLAG_CLEAR, id, ptn);
}

static s32 ef_cancel(u64 id, volatile unsigned int *count)
{
    return syscall2_s32(SYS_EVENT_FLAG_CANCEL, id, EA(count));
}

static s32 ef_get(u64 id, volatile unsigned long long *value)
{
    return syscall2_s32(SYS_EVENT_FLAG_GET, id, EA(value));
}

/* The first step that failed, and its return code. Only a call the rest
 * of the probe depends on reports here; the probe keeps going so that
 * the frame stays complete. */
static unsigned int failed_step;

static void need(unsigned int step, s32 rc)
{
    if (rc != 0 && failed_step == 0) {
        failed_step = step;
        put(A_FAIL_STEP, step);
        put(A_FAIL_RC, (u64)(long long)rc);
    }
}

/* get(id) into value_slot and rc_slot, with the value word preset. */
static void record_get(u64 id, unsigned value_slot, unsigned rc_slot, unsigned int step)
{
    s32 rc;
    out_value = CGEF_OUT_SENTINEL64;
    rc = ef_get(id, &out_value);
    put(value_slot, out_value);
    put(rc_slot, (u64)(long long)rc);
    need(step, rc);
}

/* A refused create: record its answer, the id output word after it, and
 * -- should the kernel have created a flag after all -- the destroy
 * that keeps the probe from leaking it. */
static void refused_create(const struct ef_attr *attr, unsigned rc_slot,
                           unsigned id_slot, unsigned cleanup_slot)
{
    s32 rc;
    out_id = CGEF_OUT_SENTINEL32;
    rc = ef_create(&out_id, attr, 0);
    put(rc_slot, (u64)(long long)rc);
    put(id_slot, out_id);
    if (rc == 0)
        put(cleanup_slot, (u64)(long long)ef_destroy(out_id));
    else
        put(cleanup_slot, CGEF_SLOT_NOT_NEEDED);
}

/* The on-console half of the frame-slot self-check: count the slots
 * that still hold the slot sentinel, where a value was expected, record
 * that count and write the frame. */
static void write_result_frame(void)
{
    unsigned int slot, unwritten = 0;

    for (slot = A_SENTINEL_COUNT + 1; slot < CGEF_SLOT_COUNT; slot++) {
        if (slot_get(slot) == CGEF_SLOT_SENTINEL)
            unwritten++;
    }
    put(A_SENTINEL_COUNT, unwritten);
    cgov_write_frame(result_buf, CGEF_RESULT_BYTES);
}

static int __attribute__((noinline)) abort_frame(unsigned int step, s32 rc)
{
    put(A_FAIL_STEP, step);
    put(A_FAIL_RC, (u64)(long long)rc);
    write_result_frame();
    return (int)step;
}

static unsigned int id_a, id_b, id_d, id_e, id_f, id_g, id_h;

int main(void)
{
    unsigned int slot;
    s32 rc;

    /* Preset every slot to the slot sentinel, so that a slot the probe
     * never filled is visible in the frame and in A_SENTINEL_COUNT. */
    for (slot = 0; slot < CGEF_SLOT_COUNT; slot++)
        put(slot, CGEF_SLOT_SENTINEL);
    put(A_FAIL_STEP, 0);
    put(A_FAIL_RC, 0);
    memset(&attr_zero, 0, sizeof(attr_zero));

    /* Class 1: a null id output pointer. There is no id word to read
     * back, and a create that answered 0 would leave an id the probe
     * cannot name, so this one is recorded and nothing more. */
    put(A_C1_CREATE_NULL_ID_RC, (u64)(long long)ef_create((unsigned int *)0, &attr_many, 0));

    /* Classes 2 and 4: a null attribute pointer. */
    refused_create((const struct ef_attr *)0, A_C2_CREATE_NULL_ATTR_RC,
                   A_C2_ID_WORD, A_C2_CLEANUP_DESTROY_RC);

    /* Classes 3 and 4: an attribute block of all zero bytes. */
    refused_create(&attr_zero, A_C3_CREATE_ZERO_ATTR_RC,
                   A_C3_ID_WORD, A_C3_CLEANUP_DESTROY_RC);

    /* Class 5: a valid create with a wide non-zero initial value, read
     * back by get. */
    rc = ef_create(&id_a, &attr_many, INIT_A);
    put(A_C5_CREATE_RC, (u64)(long long)rc);
    if (rc != 0)
        return abort_frame(1, rc);
    record_get(id_a, A_C5_GET_VALUE, A_C5_GET_RC, 2);

    /* Classes 6 and 7: destroy an id no create returned, and id 0. */
    put(A_C6_DESTROY_BAD_ID_RC, (u64)(long long)ef_destroy(BAD_ID));
    put(A_C7_DESTROY_ZERO_ID_RC, (u64)(long long)ef_destroy(0));

    /* Class 8: destroy a flag, then destroy the same id again. */
    rc = ef_create(&id_b, &attr_many, 0);
    put(A_C8_CREATE_RC, (u64)(long long)rc);
    if (rc != 0)
        return abort_frame(3, rc);
    rc = ef_destroy(id_b);
    put(A_C8_DESTROY1_RC, (u64)(long long)rc);
    need(4, rc);
    put(A_C8_DESTROY2_RC, (u64)(long long)ef_destroy(id_b));

    /* Classes 9 and 11: an AND wait with a zero bit pattern on a live
     * flag, and the result word after it. */
    out_res = CGEF_OUT_SENTINEL64;
    put(A_C9_WAIT_RC, (u64)(long long)ef_wait(id_a, 0, MODE_AND, &out_res, TIMEOUT_US));
    put(A_C9_RES_WORD, out_res);

    /* Class 10: a null result output pointer on a wait that the value
     * of flag A satisfies at once. The mode clears nothing, so the
     * value is unchanged either way. */
    put(A_C10_WAIT_NULL_RES_RC,
        (u64)(long long)ef_wait(id_a, SUBSET_A, MODE_AND,
                          (volatile unsigned long long *)0, TIMEOUT_US));

    /* Class 11: a wait with every mode bit set, and its result word. */
    out_res = CGEF_OUT_SENTINEL64;
    put(A_C11_WAIT_BAD_MODE_RC,
        (u64)(long long)ef_wait(id_a, SUBSET_A, MODE_ALL_BITS, &out_res, TIMEOUT_US));
    put(A_C11_RES_WORD, out_res);

    /* Class 12: a trywait with every mode bit set. */
    out_res = CGEF_OUT_SENTINEL64;
    put(A_C12_TRYWAIT_RC,
        (u64)(long long)ef_trywait(id_a, SUBSET_A, MODE_ALL_BITS, &out_res));
    put(A_C12_RES_WORD, out_res);

    /* Class 13: a trywait with AND and OR set together with a clear
     * bit. */
    out_res = CGEF_OUT_SENTINEL64;
    put(A_C13_TRYWAIT_RC,
        (u64)(long long)ef_trywait(id_a, SUBSET_A, MODE_AND_OR_CLR, &out_res));
    put(A_C13_RES_WORD, out_res);

    /* Class 14: an OR trywait with a zero bit pattern, then the value
     * of flag A, which none of classes 9 to 14 asked to change. */
    out_res = CGEF_OUT_SENTINEL64;
    put(A_C14_TRYWAIT_RC, (u64)(long long)ef_trywait(id_a, 0, MODE_OR, &out_res));
    put(A_C14_RES_WORD, out_res);
    record_get(id_a, A_C14_GET_VALUE, A_C14_GET_RC, 5);

    /* Class 15: an OR trywait with the clear-requested-bits rule on a
     * value that matches: its answer, the result it reports, and the
     * value afterwards. */
    rc = ef_create(&id_d, &attr_many, VAL_D);
    put(A_C15_CREATE_RC, (u64)(long long)rc);
    if (rc != 0)
        return abort_frame(6, rc);
    out_res = CGEF_OUT_SENTINEL64;
    put(A_C15_TRYWAIT_RC,
        (u64)(long long)ef_trywait(id_d, PTN_D, MODE_CLEAR_REQ | MODE_OR, &out_res));
    put(A_C15_RES_WORD, out_res);
    record_get(id_d, A_C15_GET_VALUE, A_C15_GET_RC, 7);

    /* Class 16: the same trywait again once the bits are gone. */
    out_res = CGEF_OUT_SENTINEL64;
    put(A_C16_TRYWAIT_RC,
        (u64)(long long)ef_trywait(id_d, PTN_D, MODE_CLEAR_REQ | MODE_OR, &out_res));
    put(A_C16_RES_WORD, out_res);

    /* Class 17: a null result output pointer on a trywait that matches.
     * The mode clears nothing, so the get after it shows the value the
     * clearing trywait of class 15 left. */
    put(A_C17_TRYWAIT_NULL_RES_RC,
        (u64)(long long)ef_trywait(id_d, SUBSET_A, MODE_OR,
                             (volatile unsigned long long *)0));
    record_get(id_d, A_C17_GET_VALUE, A_C17_GET_RC, 8);

    /* Class 18: set with id 0. */
    put(A_C18_SET_ZERO_ID_RC, (u64)(long long)ef_set(0, 1));

    /* Class 19: wide set patterns into a value that already holds bits.
     * Set 1 adds the top and bottom bits of the doubleword, set 2 adds
     * bits of the low half only, and set 3's pattern overlaps the bits
     * already there. */
    rc = ef_create(&id_e, &attr_many, VAL_E);
    put(A_C19_CREATE_RC, (u64)(long long)rc);
    if (rc != 0)
        return abort_frame(9, rc);
    rc = ef_set(id_e, SET_E1);
    put(A_C19_SET1_RC, (u64)(long long)rc);
    need(10, rc);
    record_get(id_e, A_C19_VALUE1, A_C19_GET1_RC, 11);
    rc = ef_set(id_e, SET_E2);
    put(A_C19_SET2_RC, (u64)(long long)rc);
    need(12, rc);
    record_get(id_e, A_C19_VALUE2, A_C19_GET2_RC, 13);
    rc = ef_set(id_e, SET_E3);
    put(A_C19_SET3_RC, (u64)(long long)rc);
    need(14, rc);
    record_get(id_e, A_C19_VALUE3, A_C19_GET3_RC, 15);

    /* Class 20: clear with id 0, and with an id no create returned. */
    put(A_C20_CLEAR_ZERO_ID_RC, (u64)(long long)ef_clear(0, ALL_ONES));
    put(A_C20_CLEAR_BAD_ID_RC, (u64)(long long)ef_clear(BAD_ID, ALL_ONES));

    /* Class 21: a wide clear pattern on a value with bits in both
     * halves. The value afterwards says whether the pattern names the
     * bits kept or the bits removed. */
    rc = ef_create(&id_f, &attr_many, VAL_F);
    put(A_C21_CREATE_RC, (u64)(long long)rc);
    if (rc != 0)
        return abort_frame(16, rc);
    rc = ef_clear(id_f, PTN_F);
    put(A_C21_CLEAR_RC, (u64)(long long)rc);
    need(17, rc);
    record_get(id_f, A_C21_VALUE, A_C21_GET_RC, 18);

    /* Class 22: a clear pattern of zero on a non-empty value. */
    rc = ef_create(&id_g, &attr_many, VAL_G);
    put(A_C22_CREATE_RC, (u64)(long long)rc);
    if (rc != 0)
        return abort_frame(19, rc);
    rc = ef_clear(id_g, 0);
    put(A_C22_CLEAR_RC, (u64)(long long)rc);
    record_get(id_g, A_C22_VALUE, A_C22_GET_RC, 20);

    /* Class 23: a clear pattern of all ones on a non-empty value. */
    rc = ef_create(&id_h, &attr_many, VAL_H);
    put(A_C23_CREATE_RC, (u64)(long long)rc);
    if (rc != 0)
        return abort_frame(21, rc);
    rc = ef_clear(id_h, ALL_ONES);
    put(A_C23_CLEAR_RC, (u64)(long long)rc);
    record_get(id_h, A_C23_VALUE, A_C23_GET_RC, 22);

    /* Class 24: cancel with id 0, and with an id no create returned;
     * the count word is preset before each call. */
    out_count = CGEF_OUT_SENTINEL32;
    put(A_C24_CANCEL_ZERO_ID_RC, (u64)(long long)ef_cancel(0, &out_count));
    put(A_C24_COUNT_ZERO_ID, out_count);
    out_count = CGEF_OUT_SENTINEL32;
    put(A_C24_CANCEL_BAD_ID_RC, (u64)(long long)ef_cancel(BAD_ID, &out_count));
    put(A_C24_COUNT_BAD_ID, out_count);

    /* Class 25: a live flag with no waiter. A cancel does not change
     * the value, so the get after it should still read INIT_A. */
    out_count = CGEF_OUT_SENTINEL32;
    put(A_C25_CANCEL_RC, (u64)(long long)ef_cancel(id_a, &out_count));
    put(A_C25_COUNT, out_count);
    record_get(id_a, A_C25_VALUE, A_C25_GET_RC, 23);

    /* Class 26: a null value output pointer on a live flag. */
    put(A_C26_GET_NULL_VALUE_RC,
        (u64)(long long)ef_get(id_a, (volatile unsigned long long *)0));

    /* Classes 27 and 28: get with id 0, and the value word after it. */
    out_value = CGEF_OUT_SENTINEL64;
    put(A_C27_GET_ZERO_ID_RC, (u64)(long long)ef_get(0, &out_value));
    put(A_C28_VALUE_WORD, out_value);

    /* Every flag the probe still holds goes before the frame. */
    rc = ef_destroy(id_a);
    put(A_DESTROY_A_RC, (u64)(long long)rc);
    need(24, rc);
    rc = ef_destroy(id_d);
    put(A_DESTROY_D_RC, (u64)(long long)rc);
    need(25, rc);
    rc = ef_destroy(id_e);
    put(A_DESTROY_E_RC, (u64)(long long)rc);
    need(26, rc);
    rc = ef_destroy(id_f);
    put(A_DESTROY_F_RC, (u64)(long long)rc);
    need(27, rc);
    rc = ef_destroy(id_g);
    put(A_DESTROY_G_RC, (u64)(long long)rc);
    need(28, rc);
    rc = ef_destroy(id_h);
    put(A_DESTROY_H_RC, (u64)(long long)rc);
    need(29, rc);

    write_result_frame();
    return 0;
}
