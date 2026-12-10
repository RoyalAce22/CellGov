/* Host check of the record packing of spu_insert_control_forms.
 *
 * It is not an emulator and it runs no SPU instruction. It runs the
 * packing code the SPU program runs -- spu/pack.h, included here with
 * CGOV_PACK_IMPL exactly as spu/main.c includes it -- over the whole
 * case table of spu/cases.h, in the same order, and then checks that
 * the payload image holds every record at its own place and that each
 * stored word equals the word the packer was handed:
 *
 *   - record i lies at word CGOV_HEADER_WORDS + i * CGOV_REC_WORDS,
 *     computed flat, while the packer gets there through its part and
 *     in-part counters;
 *   - all CGOV_REC_WORDS words of every record are stored, so no record
 *     is cut short;
 *   - no record overwrites another: every word of the record area is
 *     written exactly once, and the fill the image starts with is gone;
 *   - nothing is written past the payload, which a guard area after it
 *     catches, nor into the header, which the PPU program owns;
 *   - the case count is CGOV_CASES and the ordinal of record i is i;
 *   - the payload is CGOV_PAYLOAD_BYTES bytes, the size the manifest's
 *     result region gives.
 *
 * The inputs it hands the packer are the real RA and RB quadwords of
 * the case table, so the check covers the input fields the SPU program
 * stores as well as the layout; the result quadword of each case is a
 * value no other case uses, which is what catches a record landing on
 * another one.
 *
 * The packer stores words, not bytes, so this check is independent of
 * the host's byte order: on the SPU a word store is already the
 * big-endian word the frame carries.
 *
 * It also checks the instruction word arithmetic the case table's
 * comments rest on: the I7 field of each d-form case, placed at
 * CGOV_I7_SHIFT, reads back out of the word unchanged.
 *
 * Build and run it on the host, from this directory:
 *
 *   gcc -std=c99 -Wall -Wextra -O2 -o host_check host_check.c && ./host_check
 *   ./host_check --list     the ordinal, name and word of every case
 */

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "spu/cases.h"

/* The sizes first, so the image below can be declared; the packer
 * itself comes in further down, once its flush is in scope. */
#include "spu/pack.h"

/* The size the manifest's [observe] result region gives. */
#define MANIFEST_REGION_SIZE 165504

#define GUARD_WORDS 32

static unsigned int image[CGOV_PAYLOAD_BYTES / 4 + GUARD_WORDS];
static unsigned int written[CGOV_PAYLOAD_BYTES / 4 + GUARD_WORDS];

#define FILL 0xeeeeeeeeu

static int failures;

static void complain(const char *what, unsigned int where,
                     unsigned int want, unsigned int got)
{
    printf("FAIL %s at %u: want 0x%08x, got 0x%08x\n", what, where, want, got);
    failures++;
}

static void host_flush(const unsigned int *words, unsigned int part,
                       unsigned int nrec);

#define CGOV_PACK_FLUSH(words, part, nrec) host_flush((words), (part), (nrec))
#define CGOV_PACK_IMPL
#include "spu/pack.h"

static struct cgov_packer packer;

/* Every record handed to the packer, in order. */
static cgov_rec handed[CGOV_CASES];
static char names[CGOV_CASES][48];
static unsigned int handed_n;

/* The host stand-in for the SPU program's DMA part: it moves nrec
 * records from the packer's buffer into the payload image at the part's
 * offset, the same arithmetic the SPU program's mfc_put uses. */
static void host_flush(const unsigned int *words, unsigned int part,
                       unsigned int nrec)
{
    unsigned int base = CGOV_HEADER_WORDS + part * CGOV_PART_WORDS;
    unsigned int n = nrec * CGOV_REC_WORDS;
    unsigned int j;

    if (nrec == 0 || nrec > CGOV_PART_RECORDS) {
        printf("FAIL part %u moves %u records\n", part, nrec);
        failures++;
        return;
    }
    if (base + n > CGOV_PAYLOAD_BYTES / 4) {
        printf("FAIL part %u runs past the payload\n", part);
        failures++;
        return;
    }
    for (j = 0; j < n; j++) {
        image[base + j] = words[j];
        written[base + j]++;
    }
}

/* ---- the case table, in the order spu/main.c runs it ------------- */

static const char *const dform_name[4] = { "cbd", "chd", "cwd", "cdd" };
static const unsigned int dform_op[4] = {
    CGOV_OP_CBD, CGOV_OP_CHD, CGOV_OP_CWD, CGOV_OP_CDD
};
static const char *const xform_name[4] = { "cbx", "chx", "cwx", "cdx" };
static const unsigned int xform_op[4] = {
    CGOV_OP_CBX, CGOV_OP_CHX, CGOV_OP_CWX, CGOV_OP_CDX
};

/* The form the walk is on. */
static int form;

#define Q_ENTRY(NAME, A, B, C, D) { A, B, C, D },
#define N_ENTRY(NAME, A, B, C, D) #NAME,

static const unsigned int ra_i7_sweep[CGOV_RA_I7_SWEEP_COUNT][4] = {
    CGOV_RA_I7_SWEEP(Q_ENTRY)
};
static const char *const ra_i7_sweep_name[CGOV_RA_I7_SWEEP_COUNT] = {
    CGOV_RA_I7_SWEEP(N_ENTRY)
};
static const unsigned int ra_sweep[CGOV_RA_SWEEP_COUNT][4] = {
    CGOV_RA_SWEEP(Q_ENTRY)
};
static const char *const ra_sweep_name[CGOV_RA_SWEEP_COUNT] = {
    CGOV_RA_SWEEP(N_ENTRY)
};
static const unsigned int ra_unaligned[4] = { CGOV_RA_UNALIGNED };
static const unsigned int x_unaligned_ra[4] = { CGOV_X_UNALIGNED_RA };
static const unsigned int zeroq[4] = { 0u, 0u, 0u, 0u };

/* One case: the instruction word the form and the I7 field make, the
 * inputs the case reads, and a result no other case uses. */
static void expect(const char *form_name, const char *name,
                   unsigned int opcode, long imm, int has_imm,
                   const unsigned int ra[4], const unsigned int rb[4])
{
    unsigned int i = handed_n;
    unsigned int field = (unsigned int)imm & CGOV_I7_MASK;
    cgov_rec r;
    unsigned int k;

    if (i >= CGOV_CASES) {
        printf("FAIL the case table holds more than CGOV_CASES cases\n");
        failures++;
        exit(1);
    }

    r.w[0] = opcode | (has_imm ? field << CGOV_I7_SHIFT : 0u);
    r.w[1] = i;
    r.w[2] = 0;
    r.w[3] = 0;
    for (k = 0; k < 4; k++) {
        r.w[4 + k] = ra[k];
        r.w[8 + k] = rb[k];
        r.w[12 + k] = 0x90000000u + i * 16u + k;
    }

    if (has_imm) {
        if (((r.w[0] >> CGOV_I7_SHIFT) & CGOV_I7_MASK) != field)
            complain("I7 field", i, field,
                     (r.w[0] >> CGOV_I7_SHIFT) & CGOV_I7_MASK);
        if ((r.w[0] & ~(CGOV_I7_MASK << CGOV_I7_SHIFT)) != opcode)
            complain("opcode", i, opcode,
                     r.w[0] & ~(CGOV_I7_MASK << CGOV_I7_SHIFT));
    }

    if (has_imm)
        snprintf(names[i], sizeof(names[i]), "%s/i7%+ld/%s",
                 form_name, imm, name);
    else
        snprintf(names[i], sizeof(names[i]), "%s/%s", form_name, name);

    handed[handed_n++] = r;
    cgov_pack(&packer, &r);
}

static void expect_d(long imm, const unsigned int ra[4], const char *name)
{
    expect(dform_name[form], name, dform_op[form], imm, 1, ra, zeroq);
}

static void expect_x(const unsigned int ra[4], const unsigned int rb[4],
                     const char *name)
{
    expect(xform_name[form], name, xform_op[form], 0, 0, ra, rb);
}

#define H_I7SWEEP(IMM)                                                     \
    do {                                                                   \
        int k_;                                                            \
        for (k_ = 0; k_ < CGOV_RA_I7_SWEEP_COUNT; k_++)                    \
            expect_d((IMM), ra_i7_sweep[k_], ra_i7_sweep_name[k_]);        \
    } while (0);

#define H_RASWEEP(IMM)                                                     \
    do {                                                                   \
        int k_;                                                            \
        for (k_ = 0; k_ < CGOV_RA_SWEEP_COUNT; k_++)                       \
            expect_d((IMM), ra_sweep[k_], ra_sweep_name[k_]);              \
    } while (0);

#define H_WRAP(NAME, A, B, C, D, IMM)                                      \
    do {                                                                   \
        const unsigned int ra_[4] = { A, B, C, D };                        \
        expect_d((IMM), ra_, #NAME);                                       \
    } while (0);

#define H_DUNALIGNED(IMM) expect_d((IMM), ra_unaligned, "ra_unaligned");

#define H_XHIGH(NAME, AW, BW)                                              \
    do {                                                                   \
        const unsigned int ra_[4] = { AW, 0u, 0u, 0u };                    \
        const unsigned int rb_[4] = { BW, 0u, 0u, 0u };                    \
        expect_x(ra_, rb_, #NAME);                                         \
    } while (0);

#define H_XUNALIGNED(NAME, BW)                                             \
    do {                                                                   \
        const unsigned int rb_[4] = { BW, CGOV_X_UNALIGNED_RB_SLOTS };     \
        expect_x(x_unaligned_ra, rb_, #NAME);                              \
    } while (0);

static void x_pairs(void)
{
    unsigned int a, b;

    for (a = 0; a < 16; a++)
        for (b = 0; b < 16; b++) {
            const unsigned int ra[4] = { a, CGOV_X_RA_SLOTS };
            const unsigned int rb[4] = { b, CGOV_X_RB_SLOTS };
            char name[32];

            snprintf(name, sizeof(name), "pair_%x_%x", a, b);
            expect_x(ra, rb, name);
        }
}

int main(int argc, char **argv)
{
    unsigned int i, j, k;

    if (CGOV_PAYLOAD_BYTES != MANIFEST_REGION_SIZE) {
        printf("FAIL payload %d bytes, manifest region %d bytes\n",
               CGOV_PAYLOAD_BYTES, MANIFEST_REGION_SIZE);
        failures++;
    }

    for (i = 0; i < sizeof(image) / sizeof(image[0]); i++)
        image[i] = FILL;

    /* Each list expands to many statements, so each walk needs its own
     * block: the order of the records is the order of these walks. */
    for (form = 0; form < 4; form++) {
        CGOV_I7_ALL(H_I7SWEEP)
    }
    for (form = 0; form < 4; form++) {
        CGOV_I7_RA_SWEEP(H_RASWEEP)
    }
    for (form = 0; form < 4; form++) {
        CGOV_D_WRAP(H_WRAP)
    }
    for (form = 1; form < 4; form++) {
        CGOV_I7_UNALIGNED(H_DUNALIGNED)
    }
    for (form = 0; form < 4; form++) {
        x_pairs();
    }
    for (form = 0; form < 4; form++) {
        CGOV_X_HIGH(H_XHIGH)
    }
    for (form = 1; form < 4; form++) {
        CGOV_X_UNALIGNED(H_XUNALIGNED)
    }

    cgov_pack_end(&packer);

    if (handed_n != CGOV_CASES) {
        printf("FAIL the case table holds %u cases, CGOV_CASES is %d\n",
               handed_n, CGOV_CASES);
        failures++;
    }
    if (packer.total != handed_n) {
        printf("FAIL the packer took %u of %u records\n",
               packer.total, handed_n);
        failures++;
    }
    if (packer.in_part != 0) {
        printf("FAIL %u records were never flushed\n", packer.in_part);
        failures++;
    }

    /* Every record where a flat offset puts it, word for word. */
    for (i = 0; i < handed_n; i++) {
        unsigned int at = CGOV_HEADER_WORDS + i * CGOV_REC_WORDS;

        for (j = 0; j < CGOV_REC_WORDS; j++) {
            if (image[at + j] != handed[i].w[j])
                complain("record word", at + j, handed[i].w[j],
                         image[at + j]);
            if (written[at + j] != 1)
                complain("times written", at + j, 1, written[at + j]);
        }
        if (handed[i].w[1] != i)
            complain("ordinal", i, i, handed[i].w[1]);
    }

    /* The header belongs to the PPU program, and nothing lies past the
     * payload. */
    for (i = 0; i < CGOV_HEADER_WORDS; i++)
        if (image[i] != FILL || written[i] != 0)
            complain("header word touched", i, FILL, image[i]);
    for (i = 0; i < GUARD_WORDS; i++) {
        k = CGOV_PAYLOAD_BYTES / 4 + i;
        if (image[k] != FILL || written[k] != 0)
            complain("guard word touched", k, FILL, image[k]);
    }

    if (argc > 1 && strcmp(argv[1], "--list") == 0)
        for (i = 0; i < handed_n; i++)
            printf("%4u\t%-32s\t0x%08x\n", i, names[i], handed[i].w[0]);

    printf("%s: %d cases, record %d bytes, header %d bytes, payload %d bytes,"
           " %u DMA parts of up to %d bytes\n",
           failures == 0 ? "PASS" : "FAIL", CGOV_CASES, CGOV_REC_BYTES,
           CGOV_HEADER_BYTES, CGOV_PAYLOAD_BYTES, packer.part,
           CGOV_PART_BYTES);
    return failures == 0 ? 0 : 1;
}
